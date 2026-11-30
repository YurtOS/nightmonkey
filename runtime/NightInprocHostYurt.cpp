/* -*- Mode: C++; tab-width: 8; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

// The Yurt in-process host (NightInprocHost.h), over the token form of Yurt's
// JIT mount ABI (yurtos-kernel docs/abi/jit-mount.md; guest SDK 0.0.44
// yurt_jit.h): reservations and modules are tokens (rows of the caller's
// module table, never 0), not file descriptors, so nothing here is closed.
// Reserve a table range sized by the exact translated blob count, bind its
// base, assemble the blobs into one module (night_inproc_module) and mount it into the reservation, which publishes
// export __jit_entry_<i> at base + i. Reservations and reserved mounts are
// Wasmtime-only today; elsewhere yurt_jit_reserve fails (EOPNOTSUPP) and the
// shell stays interpreted. A mount belongs to the calling thread's store, so
// compiled code must only be called from the thread that mounted it.
// NIGHT_INPROCESS_DUMP=<path> in the environment writes the module there.

#include "runtime/NightInprocHost.h"

#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <yurt_jit.h>

// The live reservation token between Reserve and Install, or 0 (tokens are
// never 0). The kernel keeps an unused reservation until the address space
// goes; there is no call that gives one back.
static int32_t gReservation = 0;
static uint32_t gReservedLen = 0;
// Set once the host refuses the tier as unsupported; never retried.
static bool gRefused = false;

// "Not supported" class errors: the host has no reserved JIT mounts (the
// JavaScript host answers EOPNOTSUPP to reserve) or is not allowed to use
// them. EINVAL counts only from reserve (a count the host will not reserve);
// from the mount it can also mean the compiler produced a bad module, so a
// mount EINVAL stays loud and does not make the refusal sticky.
static bool Unsupported(int32_t rc, bool fromMount) {
  int e = -rc;
  return e == EOPNOTSUPP || e == ENOSYS || e == EPERM ||
         (e == EINVAL && !fromMount);
}

bool js::night::InprocHostRefused() { return gRefused; }

static void JitError(const char* what, int32_t rc) {
  char msg[512] = {0};
  yurt_jit_last_error(msg, sizeof(msg) - 1);
  fprintf(stderr, "night: inprocess: %s: %s%s%s\n", what, strerror(-rc),
          msg[0] ? ": " : "", msg);
}

bool js::night::InprocHostReserve(uint32_t nblobs, uint32_t* tableBase) {
  // One reservation at a time: forget one still held.
  InprocHostRelease();
  if (gRefused) {
    return false;
  }
  struct yurt_jit_info info;
  int32_t token = yurt_jit_reserve(nblobs, &info);
  if (token < 0) {
    if (Unsupported(token, false)) {
      gRefused = true;
      if (!InprocVerbose()) {
        return false;
      }
    }
    JitError("yurt_jit_reserve", token);
    return false;
  }
  if (token == 0 || info.len < nblobs || info.base < 0) {
    fprintf(stderr,
            "night: inprocess: invalid reservation: token %d, base %d, %u "
            "slots for %u requested\n",
            token, info.base, info.len, nblobs);
    return false;
  }
  gReservation = token;
  gReservedLen = info.len;
  *tableBase = static_cast<uint32_t>(info.base);
  return true;
}

// Forget the reservation (nothing to close: see gReservation).
void js::night::InprocHostRelease() {
  gReservation = 0;
  gReservedLen = 0;
}

bool js::night::InprocHostInstall(night_inproc_out_t* out,
                                  uint32_t tableBase) {
  uint32_t nblobs = night_inproc_num_blobs(out);
  if (gReservation == 0) {
    fprintf(stderr, "night: inprocess: no live table reservation to mount "
                    "into\n");
    return false;
  }
  if (nblobs > gReservedLen) {
    // Refuse an inconsistent host session before publishing anything.
    fprintf(stderr,
            "night: inprocess: batch has %u blobs but only %u table slots were "
            "reserved\n",
            nblobs, gReservedLen);
    InprocHostRelease();
    return false;
  }
  uint32_t len = 0;
  const uint8_t* module = night_inproc_module(out, &len);
  if (!module) {
    InprocHostRelease();
    return false;
  }
  if (const char* path = getenv("NIGHT_INPROCESS_DUMP")) {
    FILE* f = fopen(path, "wb");
    if (!f || fwrite(module, 1, len, f) != len) {
      fprintf(stderr, "night: inprocess: cannot write %s\n", path);
    }
    if (f) {
      fclose(f);
    }
  }
  // A mount request that names a live reservation consumes it, whatever the
  // outcome, so it is forgotten first.
  int32_t reservation = gReservation;
  InprocHostRelease();
  yurt_jit_module_t mod;
  int32_t rc =
      yurt_jit_mount_module_reserved(module, len, 0, reservation, &mod);
  if (rc < 0) {
    if (Unsupported(rc, true)) {
      gRefused = true;
      if (!InprocVerbose()) {
        return false;
      }
    }
    JitError("yurt_jit_mount_module_reserved", rc);
    return false;
  }
  struct yurt_jit_info info;
  rc = yurt_jit_query_module(mod, &info);
  if (rc < 0) {
    JitError("yurt_jit_query_module", rc);
  } else if (info.base >= 0 && static_cast<uint32_t>(info.base) == tableBase &&
             info.len >= nblobs) {
    // Entry i is at INFO.base + i, as baked into the compiled code.
    return true;
  } else {
    fprintf(stderr,
            "night: inprocess: module mounted at table[%d..+%u], compiled for "
            "table[%u..+%u]\n",
            info.base, info.len, tableBase, nblobs);
  }
  // The module stays mounted until the address space goes (an unmount only
  // closes its token), but nothing has been armed, so no script reaches its
  // entries: the driver frees the batch and stays interpreted.
  rc = yurt_jit_unmount_module(mod);
  if (rc < 0) {
    JitError("yurt_jit_unmount_module", rc);
  }
  return false;
}
