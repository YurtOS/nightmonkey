/* -*- Mode: C++; tab-width: 8; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

#ifndef night_runtime_NightInprocHost_h
#define night_runtime_NightInprocHost_h

#include <stdint.h>
#include <stdlib.h>

#include "compiler/night-compiler.h"

namespace js {
namespace night {

// The in-process host: how a compiled batch reaches the running instance's
// funcref table. One implementation is linked in, chosen at build time
// (NIGHT_INPROC_HOST):
//   runner  NightInprocHost.cpp      wasm-jit-runner's hostcall imports
//   yurt    NightInprocHostYurt.cpp  Yurt's JIT mount ABI: a reserved table
//                                    range and a self-assembled module
//
// Translation uses logical indices until all functions exist. The compiler
// then calls Reserve with the exact blob count, binds absolute indices, and
// serializes. Blob i must land at base + i:
//   InprocHostReserve(nblobs, &base)    callback from night_inproc_build
//   InprocHostInstall(out, base)        after it
//   InprocHostRelease()                 when the build fails in between
// On Yurt a reservation and a mounted module are tokens (never 0), not file
// descriptors: nothing is closed. Release only forgets the reservation (the
// kernel keeps an unused one until the address space goes), and Install
// forgets it before mounting, since the mount consumes it whatever the
// outcome.
// Reserve and Install return false, with a message on stderr, on failure;
// the caller then stays interpreted. Install releases the reservation on its
// own failures. A published module that fails validation is never armed, so
// no compiled entry of it is reached; the Yurt host closes its module token
// (the kernel keeps the module mounted until the address space goes).
//
// A host that does not support the tier (reserve or mount fails with a
// "not supported" class errno: EOPNOTSUPP, ENOSYS, EPERM, or EINVAL from the
// reserve only; a mount EINVAL may be a bad module) is a refusal, not a
// failure: the process stays interpreted without a message, InprocHostRefused() stays true for the rest
// of the process, and no later build is attempted. NIGHT_INPROC_VERBOSE=1
// prints the refusal; failures that indicate a bug stay loud either way.
bool InprocHostReserve(uint32_t nblobs, uint32_t* tableBase);
bool InprocHostInstall(night_inproc_out_t* out, uint32_t tableBase);
void InprocHostRelease();
bool InprocHostRefused();

// NIGHT_INPROC_VERBOSE=1 (diagnostics), or NIGHT_INPROC_STRICT=1 (a refusal
// is then an error and must say why): also report refusals.
inline bool InprocEnvOn(const char* name) {
  const char* v = getenv(name);
  return v && v[0] && v[0] != '0';
}
inline bool InprocVerbose() {
  return InprocEnvOn("NIGHT_INPROC_VERBOSE") ||
         InprocEnvOn("NIGHT_INPROC_STRICT");
}

}  // namespace night
}  // namespace js

#endif  // night_runtime_NightInprocHost_h
