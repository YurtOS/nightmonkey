// Native contract test for the production Yurt host TU. Link with an SDK
// include directory; only the guest hostcalls and compiler FFI are substituted.
#include "runtime/NightInprocHost.h"
#include <yurt_jit.h>
#include <assert.h>
#include <fcntl.h>
#include <unistd.h>
#include <sys/wait.h>
#include <signal.h>
#include <errno.h>
#include <stdlib.h>
#include <string>

#ifdef NDEBUG
#error "The host contract test requires assertions enabled"
#endif

static uint32_t reservedLen = 3, blobCount = 2;
static int fd, mounts, unmounts;
static int32_t mountRc, reserveRc;
static int reserveCalls;
static bool moduleAvailable = true;
static int32_t mountedBase = 40;
static int32_t queryRc, unmountRc;
extern "C" int32_t yurt_jit_reserve(uint32_t, yurt_jit_info* info) {
  fd = dup(STDOUT_FILENO);
  *info = {40, reservedLen};
  ++reserveCalls;
  if (reserveRc) {
    close(fd);
    return reserveRc;
  }
  return fd;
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
  assert(reservation == fd);
  close(reservation); // Kernel consumes even a failed mount.
  ++mounts;
  *mod = 123;
  return mountRc;
}
extern "C" int32_t yurt_jit_query_module(yurt_jit_module_t, yurt_jit_info* info) {
  *info = {mountedBase, reservedLen};
  return queryRc;
}
extern "C" int32_t yurt_jit_unmount_module(yurt_jit_module_t mod) {
  assert(mod == 123);
  ++unmounts;
  return unmountRc;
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
    reserveRc = -e;
    std::string err = CaptureStderr([&] {
      assert(!InprocHostReserve(4, &base));
      assert(InprocHostRefused());
      int before = reserveCalls;
      assert(!InprocHostReserve(4, &base));
      assert(!InprocHostReserve(4, &base));
      assert(reserveCalls == before + 1);  // no retry
    });
    assert(err.empty());
    err = CaptureStderr([&] {
      setenv("NIGHT_INPROC_VERBOSE", "1", 1);
      assert(!InprocHostReserve(4, &base));
    });
    assert(err.find("night: inprocess: yurt_jit_reserve") == 0);
  }
  // A mount refusal is quiet too; an unrelated errno stays loud.
  reserveRc = 0;
  std::string err = CaptureStderr([&] {
    assert(InprocHostReserve(4, &base));
    mountRc = -EOPNOTSUPP;
    assert(!InprocHostInstall(nullptr, base));
    assert(InprocHostRefused());
  });
  assert(err.empty());
  err = CaptureStderr([&] {
    assert(InprocHostReserve(4, &base));
    mountRc = -EIO;
    assert(!InprocHostInstall(nullptr, base));
    assert(!InprocHostRefused());
  });
  assert(err.find("yurt_jit_mount_module_reserved") != std::string::npos);
  mountRc = 0;
}

int main() {
  using namespace js::night;
  uint32_t base = 999;
  // A capped reservation must fail before batch compilation starts.
  assert(!InprocHostReserve(4, &base));
  assert(base == 999);
  assert(fcntl(fd, F_GETFD) == -1);
  InprocHostRelease();
  assert(mounts == 0);
  reservedLen = 4;
  assert(InprocHostReserve(4, &base) && base == 40);
  assert(InprocHostInstall(nullptr, base));
  InprocHostRelease();
  assert(mounts == 1);
  assert(InprocHostReserve(4, &base));
  mountRc = -5;  // EIO: a real failure, not a refusal
  assert(!InprocHostInstall(nullptr, base));
  assert(!InprocHostRefused());
  // A consumed fd can be reused immediately; Release must leave it alone.
  int replacement = dup(STDOUT_FILENO);
  assert(replacement == fd);
  InprocHostRelease();
  assert(fcntl(replacement, F_GETFD) != -1);
  close(replacement);

  // Pre-mount failures release the reservation without attempting a mount.
  mountRc = 0;
  assert(InprocHostReserve(4, &base));
  blobCount = 5;
  assert(!InprocHostInstall(nullptr, base));
  assert(fcntl(fd, F_GETFD) == -1 && mounts == 2);
  blobCount = 2;
  assert(InprocHostReserve(4, &base));
  moduleAvailable = false;
  assert(!InprocHostInstall(nullptr, base));
  assert(fcntl(fd, F_GETFD) == -1 && mounts == 2);
  moduleAvailable = true;

  // Never arm code whose published range differs from its baked indices.
  assert(InprocHostReserve(4, &base));
  mountedBase = 41;
  assert(!InprocHostInstall(nullptr, base));
  mountedBase = 40;
  assert(InprocHostReserve(4, &base));
  reservedLen = 1;
  assert(!InprocHostInstall(nullptr, base));
  InprocHostRelease();
  assert(mounts == 4);
  assert(unmounts == 2);
  reservedLen = 4;
  assert(InprocHostReserve(4, &base));
  queryRc = -5;
  assert(!InprocHostInstall(nullptr, base));
  assert(unmounts == 3);
  // If cleanup fails, continuing would leave callable entries live.
  pid_t child = fork();
  assert(child >= 0);
  if (child == 0) {
    assert(InprocHostReserve(4, &base));
    unmountRc = -5;
    InprocHostInstall(nullptr, base);
    _exit(0);
  }
  int status;
  assert(waitpid(child, &status, 0) == child);
  assert(WIFSIGNALED(status) && WTERMSIG(status) == SIGABRT);
  CheckRefusals();
}
