# NightMonkey: an AOT compiler from JavaScript to Wasm, layered on top of
# SpiderMonkey. This build consumes a SpiderMonkey build made with
# --enable-external-compiler-hooks: the spidermonkey/ directory of a
# YurtOS/yurt-firefox engine release (scripts/fetch-engine-release.sh), with
# its private headers, the compile flags libjs was built with
# (include-private/js-build-config.json) and the archives under lib/, built
# with the release's clang and WASI sysroot.
#
#   cmake -S . -B build -DSPIDERMONKEY_DIST=/path/to/release/spidermonkey \
#     -DNIGHT_TOOLCHAIN_ROOT=/path/to/release/toolchain/clang \
#     -DNIGHT_SYSROOT=/path/to/release/toolchain/sysroot-wasm32-wasi
#   cmake --build build
#
# Produces, under build/bin:
#   js               the NightMonkey wasm shell (the snapshot flow's shell)
#   js-inproc        the same shell with the in-process compiler linked in
#                    (the test lane; NIGHT_INPROCESS)
#   nightmonkey      the host AOT compiler (snapshot in, module out)
#   wasm-jit-runner  the host that runs the in-process test lane
#   inproc-shell.sh  the shell wrapper the test harnesses use
# (the last two with NIGHT_INPROC_HOST=runner only).

cmake_minimum_required(VERSION 3.20)

set(SPIDERMONKEY_DIST "" CACHE PATH
    "dist/ directory of a SpiderMonkey build with --enable-external-compiler-hooks")
option(NIGHT_INPROCESS "Build the in-process test lane (guest compiler, wasm-jit-runner)" ON)
option(NIGHT_DEBUG "Runtime diagnostics and crash-on-failure in the in-process lane" OFF)
option(NIGHT_TEST_HOOKS "Test-only shell globals in js-inproc (class-word probe, stamp helpers, lane), for scripts/run-night-tests.sh; never in js" OFF)
option(NIGHT_DEBUG_ENV "Read the NIGHT_GC_STATS and NIGHT_CENSUS_TRACE diagnostics from the environment" OFF)
# How js-inproc installs a compiled batch (runtime/NightInprocHost.h):
#   runner  wasm-jit-runner's hostcalls (env.wasm_table_size/wasm_add_funcs2)
#   yurt    Yurt's JIT mount ABI (yurt_jit_reserve + a reserved module mount)
set(NIGHT_INPROC_HOST "runner" CACHE STRING "in-process host: runner or yurt")
set_property(CACHE NIGHT_INPROC_HOST PROPERTY STRINGS runner yurt)
if(NIGHT_TEST_HOOKS AND NOT (NIGHT_INPROCESS AND NIGHT_INPROC_HOST STREQUAL "runner"))
  message(FATAL_ERROR "NIGHT_TEST_HOOKS is for the runner-hosted test lane only (NIGHT_INPROCESS=ON, NIGHT_INPROC_HOST=runner)")
endif()
# For a Yurt guest SDK whose libyurt_abi predates the reservation wrappers
# (yurt_jit_reserve, yurt_jit_mount_module_reserved): a directory holding a
# yurt_jit.h that declares them, and objects or libraries defining them. The
# header must be the token form of the ABI (checked below).
set(NIGHT_YURT_JIT_INCLUDE "" CACHE PATH "directory with a yurt_jit.h newer than the SDK's")
set(NIGHT_YURT_JIT_LIBS "" CACHE STRING "objects/libraries providing the yurt_jit reservation wrappers")
set(NIGHT_CARGO "cargo" CACHE STRING "cargo executable")
set(NIGHT_STACK_SIZE "67108864" CACHE STRING "linear-memory stack size of the shells, in bytes")
set(NIGHT_CARGO_TARGET_DIR "" CACHE PATH "cargo target directory (default: <build>/cargo; share it between build trees)")
set(NIGHT_ENGINE_VERSION "ff161" CACHE STRING
    "engine version the compiler is built for: a checked-in opcode table compiler/src/opcodes/<version>.rs and the cargo feature of the same name")
# A packaged engine's config names a bare clang/clang++ and no sysroot; the
# consumer provides both. When set, these replace the config's compilers and
# its sysroot option.
set(NIGHT_TOOLCHAIN_ROOT "" CACHE PATH
    "extracted clang toolchain: bin/clang and bin/clang++ (with their resource dir and wasm-ld) replace the engine config's compilers")
set(NIGHT_SYSROOT "" CACHE PATH "WASI sysroot that replaces the engine config's sysroot option")

if(NOT SPIDERMONKEY_DIST)
  message(FATAL_ERROR "SPIDERMONKEY_DIST is required: the dist/ directory of a SpiderMonkey build made with --enable-external-compiler-hooks (an engine release's spidermonkey/ directory: see scripts/fetch-engine-release.sh)")
endif()
get_filename_component(SPIDERMONKEY_DIST "${SPIDERMONKEY_DIST}" ABSOLUTE)
set(SM_CONFIG_JSON "${SPIDERMONKEY_DIST}/include-private/js-build-config.json")
if(NOT EXISTS "${SM_CONFIG_JSON}")
  message(FATAL_ERROR "${SM_CONFIG_JSON} not found: is this a --enable-external-compiler-hooks build?")
endif()
file(READ "${SM_CONFIG_JSON}" SM_JSON)

function(sm_json_list out key)
  string(JSON n LENGTH "${SM_JSON}" ${key})
  set(result)
  if(n GREATER 0)
    math(EXPR last "${n} - 1")
    foreach(i RANGE ${last})
      string(JSON v GET "${SM_JSON}" ${key} ${i})
      list(APPEND result "${v}")
    endforeach()
  endif()
  set(${out} "${result}" PARENT_SCOPE)
endfunction()

# The compiler command lines libjs was built with: the executable plus the
# sysroot, standard and target flags. Only the C compiler's executable is
# used (there are no C sources). NIGHT_SYSROOT replaces --sysroot X,
# --sysroot=X, -isysroot X and -isysrootX.
string(JSON SM_CXX_CMD GET "${SM_JSON}" cxx)
string(JSON SM_CC_CMD GET "${SM_JSON}" cc)
separate_arguments(SM_CXX_CMD NATIVE_COMMAND "${SM_CXX_CMD}")
separate_arguments(SM_CC_CMD NATIVE_COMMAND "${SM_CC_CMD}")
# An engine built with CCACHE=ccache (or sccache) records the launcher in
# front of its compilers; the compiler is the clang after it.
foreach(cmd SM_CXX_CMD SM_CC_CMD)
  list(GET ${cmd} 0 first)
  get_filename_component(first "${first}" NAME)
  if(first MATCHES "^s?ccache$")
    list(REMOVE_AT ${cmd} 0)
  endif()
endforeach()
list(GET SM_CXX_CMD 0 SM_CXX)
list(GET SM_CC_CMD 0 SM_CC)
list(REMOVE_AT SM_CXX_CMD 0)
if(NIGHT_TOOLCHAIN_ROOT)
  get_filename_component(NIGHT_TOOLCHAIN_ROOT "${NIGHT_TOOLCHAIN_ROOT}" ABSOLUTE)
  set(SM_CC "${NIGHT_TOOLCHAIN_ROOT}/bin/clang")
  set(SM_CXX "${NIGHT_TOOLCHAIN_ROOT}/bin/clang++")
elseif(NOT IS_ABSOLUTE "${SM_CXX}" OR NOT IS_ABSOLUTE "${SM_CC}")
  # Never a compiler from PATH: it would not match the engine's.
  message(FATAL_ERROR "${SM_CONFIG_JSON} names the compilers ${SM_CC} and ${SM_CXX}, not both absolute paths (a packaged engine): set NIGHT_TOOLCHAIN_ROOT to the clang toolchain it was built with")
endif()
if(NIGHT_SYSROOT)
  get_filename_component(NIGHT_SYSROOT "${NIGHT_SYSROOT}" ABSOLUTE)
  set(flags)
  set(skip_next FALSE)
  foreach(arg IN LISTS SM_CXX_CMD)
    if(skip_next)
      set(skip_next FALSE)
    elseif(arg STREQUAL "--sysroot" OR arg STREQUAL "-isysroot")
      set(skip_next TRUE)
    elseif(NOT arg MATCHES "^(--sysroot=|-isysroot)")
      list(APPEND flags "${arg}")
    endif()
  endforeach()
  set(SM_CXX_CMD "--sysroot=${NIGHT_SYSROOT}" ${flags})
endif()
sm_json_list(SM_OS_CXXFLAGS os_cxxflags)
sm_json_list(SM_OPTIMIZE_FLAGS optimize_flags)
sm_json_list(SM_DEBUG_FLAGS debug_flags)
sm_json_list(SM_EXTRA_CXXFLAGS extra_cxxflags)
sm_json_list(SM_DEBUG_DEFINES debug_defines)
sm_json_list(SM_LIBRARY_DEFINES library_defines)
sm_json_list(SM_FORCE_INCLUDES force_includes)
sm_json_list(SM_INCLUDE_DIRS include_dirs)
sm_json_list(SM_LIBRARIES libraries)
string(JSON SM_RUST_TARGET GET "${SM_JSON}" rust_target)
string(JSON SM_OS_ARCH GET "${SM_JSON}" os_arch)

set(CMAKE_SYSTEM_NAME Generic)
set(CMAKE_SYSTEM_PROCESSOR wasm32)
set(CMAKE_C_COMPILER "${SM_CC}")
set(CMAKE_CXX_COMPILER "${SM_CXX}")
set(CMAKE_C_COMPILER_WORKS TRUE)
set(CMAKE_CXX_COMPILER_WORKS TRUE)
set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)
set(CMAKE_EXECUTABLE_SUFFIX "")

project(nightmonkey C CXX)

# Every engine-facing TU is compiled exactly as libjs was: same sysroot,
# standard, target, ABI-affecting flags, defines and force-included
# configuration headers, so the private headers describe the same layouts.
set(NIGHT_CXX_FLAGS ${SM_CXX_CMD} ${SM_OS_CXXFLAGS} ${SM_OPTIMIZE_FLAGS}
    ${SM_DEBUG_FLAGS} ${SM_EXTRA_CXXFLAGS})
set(NIGHT_DEFINES ENABLE_JS_NIGHTMONKEY=1)
# The bytecode semantics version of the selected opcode table, for the C++
# runtime's per-version code (runtime/NightEngineVersion.h, which checks it
# against the engine's JSOP_SEMANTICS_VERSION).
set(NIGHT_OPCODE_TABLE "${CMAKE_SOURCE_DIR}/compiler/src/opcodes/${NIGHT_ENGINE_VERSION}.rs")
if(NOT EXISTS "${NIGHT_OPCODE_TABLE}")
  message(FATAL_ERROR "NIGHT_ENGINE_VERSION=${NIGHT_ENGINE_VERSION}: no opcode table ${NIGHT_OPCODE_TABLE}")
endif()
# Read at configure time: a regenerated table must re-run CMake.
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${NIGHT_OPCODE_TABLE}")
file(STRINGS "${NIGHT_OPCODE_TABLE}" NIGHT_SEMANTICS_LINE
     REGEX "^pub const JSOP_SEMANTICS_VERSION: u32 = [0-9]+")
if(NOT NIGHT_SEMANTICS_LINE MATCHES "^pub const JSOP_SEMANTICS_VERSION: u32 = ([0-9]+)")
  message(FATAL_ERROR "${NIGHT_OPCODE_TABLE} records no JSOP_SEMANTICS_VERSION: regenerate it with scripts/gen_opcodes.py")
endif()
list(APPEND NIGHT_DEFINES "NIGHT_JSOP_SEMANTICS_VERSION=${CMAKE_MATCH_1}")
# The Firefox major version of the selected engine (ff160 -> 160), for what the
# opcode table cannot tell apart: 160 has 159's opcodes and semantics version
# but different Value tags (runtime/NightEngineVersion.h), and 161 moves a
# shape flag bit (runtime/NightInlineHeap.cpp).
if(NOT NIGHT_ENGINE_VERSION MATCHES "^ff([0-9]+)$")
  message(FATAL_ERROR "NIGHT_ENGINE_VERSION=${NIGHT_ENGINE_VERSION}: expected ff<Firefox major version>")
endif()
list(APPEND NIGHT_DEFINES "NIGHT_ENGINE_FF=${CMAKE_MATCH_1}")
foreach(d ${SM_DEBUG_DEFINES})
  list(APPEND NIGHT_DEFINES "${d}=1")
endforeach()
foreach(d ${SM_LIBRARY_DEFINES})
  list(APPEND NIGHT_DEFINES "${d}")
endforeach()
if(NIGHT_DEBUG)
  list(APPEND NIGHT_DEFINES NIGHTMONKEY_DEBUG=1)
endif()
if(NIGHT_DEBUG_ENV)
  list(APPEND NIGHT_DEFINES NIGHT_DEBUG_ENV=1)
endif()
set(NIGHT_INCLUDE_DIRS "${CMAKE_SOURCE_DIR}")
foreach(d ${SM_INCLUDE_DIRS})
  list(APPEND NIGHT_INCLUDE_DIRS "${SPIDERMONKEY_DIST}/${d}")
endforeach()
set(NIGHT_FORCE_INCLUDE_FLAGS)
foreach(h ${SM_FORCE_INCLUDES})
  # SHELL: keeps CMake from de-duplicating the repeated -include.
  list(APPEND NIGHT_FORCE_INCLUDE_FLAGS "SHELL:-include ${SPIDERMONKEY_DIST}/include-private/${h}")
endforeach()

function(night_engine_target name)
  target_compile_options(${name} PRIVATE ${NIGHT_CXX_FLAGS} ${NIGHT_FORCE_INCLUDE_FLAGS}
      -Wall -Wno-invalid-offsetof -Wno-unused-private-field)
  target_compile_definitions(${name} PRIVATE ${NIGHT_DEFINES})
  target_include_directories(${name} PRIVATE ${NIGHT_INCLUDE_DIRS})
endfunction()

# The in-process sources are compiled into the runtime archive but only pulled
# into a shell that references them (js-inproc); the snapshot shell stays free
# of the runner's hostcall imports.
function(night_inprocess_target name)
  target_compile_definitions(${name} PRIVATE ENABLE_JS_NIGHTMONKEY_INPROCESS=1)
endfunction()

# --- the night runtime -------------------------------------------------------
set(NIGHT_RUNTIME_SOURCES
    runtime/NightEntry.cpp
    runtime/NightGenerator.cpp
    runtime/NightHooks.cpp
    runtime/NightInlineCaches.cpp
    runtime/NightInlineHeap.cpp
    runtime/NightOps.cpp
    runtime/NightOpsInterp.cpp
    runtime/NightRegExp.cpp
    runtime/NightRegistration.cpp
    runtime/NightRuntime.cpp
    runtime/NightRuntimeSlots.cpp
    runtime/NightSnapshotExtras.cpp
    runtime/NightStack.cpp)
if(NIGHT_INPROCESS)
  list(APPEND NIGHT_RUNTIME_SOURCES runtime/NightInproc.cpp)
  if(NIGHT_INPROC_HOST STREQUAL "runner")
    list(APPEND NIGHT_RUNTIME_SOURCES runtime/NightInprocHost.cpp)
  elseif(NIGHT_INPROC_HOST STREQUAL "yurt")
    list(APPEND NIGHT_RUNTIME_SOURCES runtime/NightInprocHostYurt.cpp)
    # NightInprocHostYurt.cpp needs the token form of the JIT mount ABI
    # (reservation and module tokens, not file descriptors: it never closes
    # one). Find the yurt_jit.h the runtime's compile resolves (same flags and
    # include order) and refuse one that does not document reservation tokens
    # (an fd-era SDK). Both ABIs pass int32_t, so this keys on the header's
    # documentation: every token-form yurt_jit.h says "reservation token".
    set(probe "${CMAKE_BINARY_DIR}/night_yurt_jit_probe.cpp")
    file(WRITE "${probe}" "#include <yurt_jit.h>\n")
    set(probe_includes)
    if(NIGHT_YURT_JIT_INCLUDE)
      get_filename_component(dir "${NIGHT_YURT_JIT_INCLUDE}" ABSOLUTE)
      list(APPEND probe_includes "-I${dir}")
    endif()
    foreach(dir ${NIGHT_INCLUDE_DIRS})
      list(APPEND probe_includes "-I${dir}")
    endforeach()
    execute_process(
      COMMAND "${SM_CXX}" ${NIGHT_CXX_FLAGS} ${probe_includes} -M "${probe}"
      OUTPUT_VARIABLE probe_deps ERROR_VARIABLE probe_err RESULT_VARIABLE probe_rc)
    # -M escapes a space in a path as "\ ".
    string(REPLACE "\\ " "<night-space>" probe_deps "${probe_deps}")
    string(REGEX MATCH "[^ \t\r\n\\]*yurt_jit\\.h" yurt_jit_h "${probe_deps}")
    string(REPLACE "<night-space>" " " yurt_jit_h "${yurt_jit_h}")
    if(NOT probe_rc EQUAL 0 OR NOT yurt_jit_h OR NOT IS_ABSOLUTE "${yurt_jit_h}" OR NOT EXISTS "${yurt_jit_h}")
      message(FATAL_ERROR "NIGHT_INPROC_HOST=yurt: the compiler finds no yurt_jit.h (use the guest SDK's sysroot or NIGHT_YURT_JIT_INCLUDE): ${probe_err}")
    endif()
    file(READ "${yurt_jit_h}" yurt_jit_text)
    if(NOT yurt_jit_text MATCHES "reservation token")
      message(FATAL_ERROR "${yurt_jit_h} has no token-based JIT reservation (an fd-era SDK): use the token form, as in guest SDK 0.0.44")
    endif()
  else()
    message(FATAL_ERROR "NIGHT_INPROC_HOST must be runner or yurt, not ${NIGHT_INPROC_HOST}")
  endif()
endif()
add_library(night_runtime STATIC ${NIGHT_RUNTIME_SOURCES})
night_engine_target(night_runtime)
if(NIGHT_INPROCESS)
  night_inprocess_target(night_runtime)
  if(NIGHT_YURT_JIT_INCLUDE)
    target_include_directories(night_runtime BEFORE PRIVATE "${NIGHT_YURT_JIT_INCLUDE}")
  endif()
endif()

# --- the opcode table check ------------------------------------------------------
# The compiler's opcode table is generated ahead of time from the engine's
# Opcodes.h and checked in (compiler/src/opcodes/<version>.rs, selected by
# the cargo feature of the same name). This checks that the table for
# NIGHT_ENGINE_VERSION is what the SpiderMonkey being built against
# generates, so an engine with different bytecode is refused rather than
# miscompiled. Everything built against the engine depends on it.
find_program(NIGHT_PYTHON python3 REQUIRED DOC "python3, for scripts/gen_opcodes.py")
add_custom_target(night_opcodes_check
  COMMAND ${NIGHT_PYTHON} "${CMAKE_SOURCE_DIR}/scripts/gen_opcodes.py" check
          ${NIGHT_ENGINE_VERSION} "${SPIDERMONKEY_DIST}/include-private/vm/Opcodes.h"
  WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
  COMMENT "Checking the ${NIGHT_ENGINE_VERSION} opcode table against the engine's Opcodes.h"
  VERBATIM)
add_dependencies(night_runtime night_opcodes_check)

# --- cargo-built pieces ----------------------------------------------------------
set(CARGO_TARGET_DIR "${CMAKE_BINARY_DIR}/cargo")
if(NIGHT_CARGO_TARGET_DIR)
  set(CARGO_TARGET_DIR "${NIGHT_CARGO_TARGET_DIR}")
endif()
set(CARGO_ENV "CARGO_TARGET_DIR=${CARGO_TARGET_DIR}")
# The engine version, as a cargo feature.
set(CARGO_ENGINE_FEATURES --no-default-features --features ${NIGHT_ENGINE_VERSION})
set(NIGHT_BIN_DIR "${CMAKE_BINARY_DIR}/bin")
file(MAKE_DIRECTORY "${NIGHT_BIN_DIR}")

# The host AOT compiler (snapshot in, module out) with wizer driving built in.
add_custom_target(nightmonkey_host ALL
  COMMAND ${CMAKE_COMMAND} -E env ${CARGO_ENV} RUSTFLAGS=-Cdebuginfo=0
          ${NIGHT_CARGO} build --release -p nightmonkey ${CARGO_ENGINE_FEATURES} --features wizen,parallel
  COMMAND ${CMAKE_COMMAND} -E copy_if_different
          "${CARGO_TARGET_DIR}/release/nightmonkey" "${NIGHT_BIN_DIR}/nightmonkey"
  WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
  BYPRODUCTS "${NIGHT_BIN_DIR}/nightmonkey"
  COMMENT "cargo: nightmonkey (host)"
  VERBATIM)
add_dependencies(nightmonkey_host night_opcodes_check)

if(NIGHT_INPROCESS)
  # The guest compiler: night-compiler and night-snapshot as one staticlib
  # for the shell's target, linked into the shell next to libjsrust.a.
  set(NIGHT_GUEST_LIB "${CARGO_TARGET_DIR}/${SM_RUST_TARGET}/release/libnight_guest.a")
  add_custom_target(night_guest ALL
    COMMAND ${CMAKE_COMMAND} -E env ${CARGO_ENV} RUSTFLAGS=-Cdebuginfo=0
            ${NIGHT_CARGO} build --release -p night-guest ${CARGO_ENGINE_FEATURES} --target ${SM_RUST_TARGET}
    WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
    BYPRODUCTS "${NIGHT_GUEST_LIB}"
    COMMENT "cargo: night-guest (${SM_RUST_TARGET})"
    VERBATIM)
  add_dependencies(night_guest night_opcodes_check)
endif()

if(NIGHT_INPROCESS AND NIGHT_INPROC_HOST STREQUAL "runner")
  # The host that runs the in-process lane (hostcalls that inject compiled
  # bodies into the running shell instance).
  add_custom_target(wasm_jit_runner ALL
    COMMAND ${CMAKE_COMMAND} -E env ${CARGO_ENV} RUSTFLAGS=-Cdebuginfo=0
            ${NIGHT_CARGO} build --release -p wasm-jit-runner
    COMMAND ${CMAKE_COMMAND} -E copy_if_different
            "${CARGO_TARGET_DIR}/release/wasm-jit-runner" "${NIGHT_BIN_DIR}/wasm-jit-runner"
    WORKING_DIRECTORY "${CMAKE_SOURCE_DIR}"
    BYPRODUCTS "${NIGHT_BIN_DIR}/wasm-jit-runner"
    COMMENT "cargo: wasm-jit-runner (host)"
    VERBATIM)
endif()

# --- the shells --------------------------------------------------------------------
set(NIGHT_SM_LIBS)
foreach(l ${SM_LIBRARIES})
  list(APPEND NIGHT_SM_LIBS "${SPIDERMONKEY_DIST}/${l}")
endforeach()

# Links a NightMonkey shell: the runtime, SpiderMonkey's shell/engine
# archives and the libs. The memory and funcref table are exported (and the
# table growable) so appended and injected code can share them; the deep
# stack is for the in-process compiler's lowering, which recurses on the main
# stack. The linker driver needs the same sysroot/target as the compiler.
function(night_shell name)
  add_executable(${name} shell/nightshell.cpp)
  night_engine_target(${name})
  target_include_directories(${name} PRIVATE "${CMAKE_SOURCE_DIR}/third_party/wizer")
  set_target_properties(${name} PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${NIGHT_BIN_DIR}")
  target_link_libraries(${name} PRIVATE night_runtime ${NIGHT_SM_LIBS} ${ARGN} m)
  target_link_options(${name} PRIVATE ${SM_CXX_CMD}
      -Wl,-z,stack-size=${NIGHT_STACK_SIZE} -Wl,--stack-first
      -Wl,--export-memory -Wl,--export-table -Wl,--growable-table
      -lwasi-emulated-process-clocks -lwasi-emulated-getpid)
endfunction()

# The snapshot flow's shell: what `nightmonkey --shell` wizens.
night_shell(js)

if(NIGHT_INPROCESS)
  # The test lane's shell, with the guest compiler linked in. Two Rust static
  # libraries meet here: SpiderMonkey's libjsrust.a, whose LTO-merged object
  # carries its own copy of std's unmangled runtime symbols
  # (rust_eh_personality, the panic and allocator shims), and the guest
  # compiler with the prebuilt std. The first definition wins and every copy
  # routes through the same allocator shim.
  night_shell(js-inproc "${NIGHT_GUEST_LIB}" ${NIGHT_YURT_JIT_LIBS})
  night_inprocess_target(js-inproc)
  add_dependencies(js-inproc night_guest)
  target_link_options(js-inproc PRIVATE -Wl,--allow-multiple-definition)
  # The night-test lane's globals (shell/nightshell.cpp): on this target
  # only, so the snapshot flow's shell above never has them.
  if(NIGHT_TEST_HOOKS)
    target_compile_definitions(js-inproc PRIVATE NIGHT_TEST_HOOKS=1)
  endif()
endif()

if(NIGHT_INPROCESS AND NIGHT_INPROC_HOST STREQUAL "runner")
  # The layout table's unit tests (runtime/NightLayoutTable.h), built for the
  # shell's wasm32 target without the engine and run under wasm-jit-runner by
  # scripts/test-layout-table.py. The linker driver needs the compiler's
  # sysroot/target; the runner's module rewrite expects an exported memory
  # and a growable exported table, as in a shell.
  add_executable(night-layout-test tests/runtime/layout_table_test.cpp)
  night_engine_target(night-layout-test)
  set_target_properties(night-layout-test PROPERTIES RUNTIME_OUTPUT_DIRECTORY "${NIGHT_BIN_DIR}")
  target_link_options(night-layout-test PRIVATE ${SM_CXX_CMD}
      -Wl,--export-memory -Wl,--export-table -Wl,--growable-table)

  # The harness wrapper: runs js-inproc under wasm-jit-runner.
  configure_file(scripts/inproc-shell.sh.in "${NIGHT_BIN_DIR}/inproc-shell.sh" @ONLY)
  file(CHMOD "${NIGHT_BIN_DIR}/inproc-shell.sh" PERMISSIONS OWNER_READ OWNER_WRITE OWNER_EXECUTE GROUP_READ GROUP_EXECUTE WORLD_READ WORLD_EXECUTE)
endif()
