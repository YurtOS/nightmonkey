// Native contract test for the production Yurt host TU. Link with an SDK
// include directory; only the guest hostcalls and compiler FFI are substituted.
//
// Reservations and modules are tokens, not file descriptors. The substituted
// yurt_jit_reserve hands out the number of a live fd (the canary) as its
// token, and the substituted mount another (modCanary) as its module token,
// so a host that close()s either closes a canary and the test sees it.
#include "runtime/NightInprocHost.h"
#include <yurt_jit.h>
#include <assert.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/wait.h>
#include <errno.h>
#include <stdlib.h>
#include <string>

#ifdef NDEBUG
#error "The host contract test requires assertions enabled"
#endif

static uint32_t reservedLen = 3, blobCount = 2;
static int canary, modCanary;
static int32_t token;
static int reserves, mounts, unmounts;
static int32_t mountRc;
static bool moduleAvailable = true;
static int32_t mountedBase = 40;
static int32_t queryRc, unmountRc;
extern "C" int32_t yurt_jit_reserve(uint32_t, yurt_jit_info* info) {
  ++reserves;
  *info = {40, reservedLen};
  return token;
}
extern "C" int32_t yurt_jit_last_error(char*, uint32_t) { return 0; }
extern "C" uint32_t night_inproc_num_blobs(night_inproc_out_t*) { return blobCount; }
extern "C" const uint8_t* night_inproc_module(night_inproc_out_t*, uint32_t* len) {
  static uint8_t bytes[8] = {};
  *len = sizeof(bytes);
  return moduleAvailable ? bytes : nullptr;
}
extern "C" int32_t yurt_jit_mount_module_reserved(const void*, uint32_t,
    uint32_t, int32_t reservation, yurt_jit_module_t* mod) {
  assert(reservation == token);
  // The kernel consumes the reservation whatever the outcome.
  ++mounts;
  if (mountRc == 0) {
    *mod = modCanary;
  }
  return mountRc;
}
extern "C" int32_t yurt_jit_query_module(yurt_jit_module_t mod, yurt_jit_info* info) {
  assert(mod == modCanary);
  *info = {mountedBase, reservedLen};
  return queryRc;
}
extern "C" int32_t yurt_jit_unmount_module(yurt_jit_module_t mod) {
  assert(mod == modCanary);
  ++unmounts;
  return unmountRc;
}
static bool canaryOpen() {
  return fcntl(canary, F_GETFD) != -1 && fcntl(modCanary, F_GETFD) != -1;
}
// Runs `body` in a child with stderr captured; returns what it wrote.
template <class F>
static std::string CaptureStderr(F body) {
  int p[2];
  assert(pipe(p) == 0);
  pid_t pid = fork();
  assert(pid >= 0);
  if (pid == 0) {
    dup2(p[1], STDERR_FILENO);
    close(p[0]);
    close(p[1]);
    body();
    _exit(0);
  }
  close(p[1]);
  std::string out;
  char buf[256];
  ssize_t n;
  while ((n = read(p[0], buf, sizeof buf)) > 0) out.append(buf, n);
  close(p[0]);
  int st;
  assert(waitpid(pid, &st, 0) == pid && WIFEXITED(st) && WEXITSTATUS(st) == 0);
  return out;
}

static void CheckRefusals() {
  using namespace js::night;
  uint32_t base = 0;
  unsetenv("NIGHT_INPROC_STRICT");
  unsetenv("NIGHT_INPROC_VERBOSE");
  // The host refuses the tier: silent by default, no retry, loud on request.
  for (int e : {EOPNOTSUPP, ENOSYS, EINVAL, EPERM}) {
    token = -e;
    std::string err = CaptureStderr([&] {
      assert(!InprocHostReserve(4, &base));
      assert(InprocHostRefused());
      int before = reserves;
      assert(!InprocHostReserve(4, &base));
      assert(!InprocHostReserve(4, &base));
      assert(reserves == before);  // no retry
    });
    assert(err.empty());
    err = CaptureStderr([&] {
      setenv("NIGHT_INPROC_VERBOSE", "1", 1);
      assert(!InprocHostReserve(4, &base));
    });
    assert(err.find("night: inprocess: yurt_jit_reserve") == 0);
  }
  // A mount refusal is quiet too; EINVAL from the mount (possibly a bad
  // module) and unrelated errnos stay loud and are not sticky.
  token = canary;
  std::string err;
  for (int e : {EOPNOTSUPP, ENOSYS, EPERM}) {
    mountRc = -e;
    err = CaptureStderr([&] {
      assert(InprocHostReserve(4, &base));
      assert(!InprocHostInstall(nullptr, base));
      assert(InprocHostRefused());
    });
    assert(err.empty());
  }
  for (int e : {EIO, EINVAL}) {
    mountRc = -e;
    err = CaptureStderr([&] {
      assert(InprocHostReserve(4, &base));
      assert(!InprocHostInstall(nullptr, base));
      assert(!InprocHostRefused());
    });
    assert(err.find("yurt_jit_mount_module_reserved") != std::string::npos);
  }
  mountRc = 0;
}

int main() {
  using namespace js::night;
  canary = dup(STDOUT_FILENO);
  modCanary = dup(STDOUT_FILENO);
  assert(canary > 0 && modCanary > 0);
  token = canary;
  uint32_t base = 999;

  // A capped reservation fails before batch compilation starts. The kernel
  // keeps it until the address space goes; there is nothing to close.
  assert(!InprocHostReserve(4, &base));
  assert(base == 999 && canaryOpen());
  InprocHostRelease();
  assert(canaryOpen() && mounts == 0);
  // Token 0 names nothing.
  reservedLen = 4;
  token = 0;
  assert(!InprocHostReserve(4, &base) && base == 999);
  assert(!InprocHostInstall(nullptr, 40));
  assert(mounts == 0);
  token = canary;

  // A successful mount; Release afterwards forgets nothing live.
  assert(InprocHostReserve(4, &base) && base == 40);
  assert(InprocHostInstall(nullptr, base));
  InprocHostRelease();
  assert(mounts == 1 && unmounts == 0 && canaryOpen());
  // Install without a live reservation refuses before mounting, even for a
  // batch that would fit in zero slots.
  assert(!InprocHostInstall(nullptr, base));
  blobCount = 0;
  assert(!InprocHostInstall(nullptr, base));
  blobCount = 2;
  assert(mounts == 1);

  // A failed mount consumed the reservation: it is forgotten, not closed,
  // and nothing is unmounted (no module token was written).
  assert(InprocHostReserve(4, &base));
  mountRc = -5;  // EIO: a real failure, not a refusal
  assert(!InprocHostInstall(nullptr, base));
  assert(!InprocHostRefused());
  assert(mounts == 2 && unmounts == 0 && canaryOpen());
  assert(!InprocHostInstall(nullptr, base));
  assert(mounts == 2);
  InprocHostRelease();
  assert(canaryOpen());
  mountRc = 0;

  // Pre-mount failures forget the reservation without attempting a mount.
  assert(InprocHostReserve(4, &base));
  blobCount = 5;
  assert(!InprocHostInstall(nullptr, base));
  assert(mounts == 2 && canaryOpen());
  blobCount = 2;
  assert(!InprocHostInstall(nullptr, base));
  assert(mounts == 2);
  assert(InprocHostReserve(4, &base));
  moduleAvailable = false;
  assert(!InprocHostInstall(nullptr, base));
  assert(mounts == 2 && canaryOpen());
  moduleAvailable = true;
  assert(!InprocHostInstall(nullptr, base));
  assert(mounts == 2);

  // A reservation still held is dropped (forgotten) by the next Reserve.
  assert(InprocHostReserve(4, &base));
  assert(InprocHostReserve(4, &base));
  assert(reserves == 8 && canaryOpen());
  InprocHostRelease();

  // Never arm code whose published range differs from its baked indices:
  // close the module token and stay interpreted.
  assert(InprocHostReserve(4, &base));
  mountedBase = 41;
  assert(!InprocHostInstall(nullptr, base));
  mountedBase = 40;
  assert(InprocHostReserve(4, &base));
  reservedLen = 1;
  assert(!InprocHostInstall(nullptr, base));
  reservedLen = 4;
  assert(mounts == 4 && unmounts == 2 && canaryOpen());
  assert(InprocHostReserve(4, &base));
  queryRc = -5;
  assert(!InprocHostInstall(nullptr, base));
  assert(mounts == 5 && unmounts == 3 && canaryOpen());
  queryRc = 0;
  // A failed unmount is reported, not fatal: nothing was armed, so no
  // script reaches the module's entries.
  assert(InprocHostReserve(4, &base));
  mountedBase = 41;
  unmountRc = -22;
  assert(!InprocHostInstall(nullptr, base));
  assert(mounts == 6 && unmounts == 4 && canaryOpen());
  CheckRefusals();
  close(canary);
  close(modCanary);
  return 0;
}
