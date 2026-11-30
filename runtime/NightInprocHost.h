/* -*- Mode: C++; tab-width: 8; indent-tabs-mode: nil; c-basic-offset: 2 -*-
 * vim: set ts=8 sts=2 et sw=2 tw=80: */

#ifndef night_runtime_NightInprocHost_h
#define night_runtime_NightInprocHost_h

#include <stdint.h>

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
bool InprocHostReserve(uint32_t nblobs, uint32_t* tableBase);
bool InprocHostInstall(night_inproc_out_t* out, uint32_t tableBase);
void InprocHostRelease();

}  // namespace night
}  // namespace js

#endif  // night_runtime_NightInprocHost_h
