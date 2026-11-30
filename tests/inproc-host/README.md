Run the native Yurt host contract test against the installed SDK header:

The SDK's `yurt_jit.h` must be the token form of the JIT mount ABI
(reservations and modules are tokens, not file descriptors; its comments say
"reservation token"), as in guest SDK 0.0.44. Use a current SDK header; do
not add local declarations.
Keep assertions enabled: the test rejects builds with `NDEBUG`.

```sh
c++ -std=c++17 -Wall -Wextra -Werror -I. -idirafter "$YURT_SDK/include" \
  runtime/NightInprocHostYurt.cpp tests/inproc-host/yurt.cpp \
  -o /tmp/nightmonkey-inproc-host-test
/tmp/nightmonkey-inproc-host-test
cargo test -p night-compiler --lib
```

The C++ test exercises the production host translation unit with substituted
compiler FFI and Yurt calls. The substituted `yurt_jit_reserve` hands out the
number of a live fd as its reservation token, and the substituted mount
another one as its module token, so a host that closes either is caught.
It covers early rejection of capped and zero-token reservations, successful
mounting, failed mounts consuming their reservation, refusing an install
without a live reservation, and closing the module token (without aborting,
even when that fails) for a mount whose published range does not match.
A host that refuses the tier (EOPNOTSUPP, ENOSYS or EPERM from reserve or mount; EINVAL from reserve
only) stays silent, once per
process, unless `NIGHT_INPROC_VERBOSE=1`.
The Rust assembler test uses real Wasmtime shared memory, a funcref table,
and named helper imports; it publishes entries at a reserved base and executes
an indirect call through that table. These tests do not replace an end-to-end
Yurt guest run through the kernel mount syscall.
