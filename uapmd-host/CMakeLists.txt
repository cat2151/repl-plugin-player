cmake_minimum_required(VERSION 3.28)
project(repl_plugin_player LANGUAGES C CXX)
get_filename_component(REPL_PROJECT_ROOT "${CMAKE_CURRENT_SOURCE_DIR}/.." ABSOLUTE)
set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(UAPMD_BUILD_TESTS OFF CACHE BOOL "" FORCE)
set(REMIDY_BUILD_CONFIG Release CACHE STRING "" FORCE)
set(UAPMD_DIR "${REPL_PROJECT_ROOT}/../uapmd" CACHE PATH "UAPMD checkout")
if(MSVC)
    add_compile_options(/utf-8 /EHsc)
    add_compile_definitions(NOMINMAX)
endif()
include("${UAPMD_DIR}/source/cmake/CPM.cmake")
# UAPMD configures its GUI shell even though this app links only its model.
# Reuse its already patched local shell dependency on reconfigure. Verify the
# entire upstream patch first; never update/reapply a moving branch over it.
set(REPL_TIMELINE_SOURCE "${CMAKE_BINARY_DIR}/_deps/imtimeline-src")
if(EXISTS "${REPL_TIMELINE_SOURCE}/TimelineCore/TimelineDefines.h")
    execute_process(COMMAND git -C "${REPL_TIMELINE_SOURCE}" apply --reverse --check
        "${UAPMD_DIR}/external/patches/imtimeline.patch" RESULT_VARIABLE patch_check)
    if(NOT patch_check EQUAL 0)
        message(FATAL_ERROR "App-local ImTimeline does not match UAPMD's patch; preserve and inspect build/_deps/imtimeline-src")
    endif()
    CPMDeclarePackage(ImTimeline NAME ImTimeline SOURCE_DIR "${REPL_TIMELINE_SOURCE}" DOWNLOAD_ONLY YES)
endif()
add_subdirectory("${UAPMD_DIR}" uapmd EXCLUDE_FROM_ALL)
include("${REPL_PROJECT_ROOT}/patches/uapmd/note-monitor/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/script-api/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/parameter-metadata/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/mutation-job-json/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/catalog-cache-startup/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/catalog-swap-on-main/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/clap-catalog-complete/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/loop-end-note-off/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/clap-note-dialect/CMakeLists.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/headless-clap-host/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/parameter-value-sweeps/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/dag-builtins/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/graph-endpoint-resolution/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/device-buffer-size/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/playback-only-device/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/headless-stream-mute/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/playback-device-name/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/frozen-loop-playback/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/preroll-before-start/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/freeze-monitor/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/freeze-project-load/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/frozen-loop-prefetch/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/evolve-graphs/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/node-scope/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/signal-activity/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/render-skip-restore/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/master-scope/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/device-resize-keeps-buses/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/clap-plugin-handle/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/clap-sysex-input/apply.cmake")
include("${REPL_PROJECT_ROOT}/patches/uapmd/plugin-change-keeps-audio/apply.cmake")
# Share the estimators between the pitch overlay and UAPMD's MIDI 2.0 transcription.
set(UAPMD_MIR_DIR "${UAPMD_DIR}/source/uapmd-mir/src")
set(UAPMD_PITCH_DIR "${UAPMD_MIR_DIR}/pitch-detection")
add_library(uapmd_host SHARED
    uapmd_host.cpp
    pitch_api.cpp
    "${UAPMD_MIR_DIR}/PitchTranscription.cpp"
    "${UAPMD_MIR_DIR}/NoteClipWriter.cpp"
    "${UAPMD_PITCH_DIR}/autocorrelation.cpp"
    "${UAPMD_PITCH_DIR}/parabolic_interpolation.cpp"
    "${UAPMD_PITCH_DIR}/HmmStub.cpp"
    "${CPM_PACKAGE_pitch_detection_SOURCE_DIR}/src/mpm.cpp"
    "${CPM_PACKAGE_pitch_detection_SOURCE_DIR}/src/yin.cpp")
target_include_directories(uapmd_host PRIVATE "${UAPMD_MIR_DIR}" "${UAPMD_PITCH_DIR}" "${CPM_PACKAGE_pocketfft_SOURCE_DIR}")
target_link_libraries(uapmd_host PRIVATE uapmd-app-model remidy-gui ResEmbed)
execute_process(COMMAND git -C "${UAPMD_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE UAPMD_REVISION OUTPUT_STRIP_TRAILING_WHITESPACE COMMAND_ERROR_IS_FATAL ANY)
target_compile_definitions(uapmd_host PRIVATE REPL_UAPMD_REVISION="${UAPMD_REVISION}")
set_target_properties(uapmd_host PROPERTIES
    RUNTIME_OUTPUT_DIRECTORY "$<1:${CMAKE_BINARY_DIR}/out>"
    ARCHIVE_OUTPUT_DIRECTORY "$<1:${CMAKE_BINARY_DIR}/out>")

# UAPMD overwrites the cache and several individual targets with /MD. Apply the
# Rust-selected runtime after adding every dependency; never edit its checkout.
if(MSVC AND REPL_MSVC_RUNTIME_LIBRARY)
    function(repl_set_msvc_runtime directory)
        get_property(targets DIRECTORY "${directory}" PROPERTY BUILDSYSTEM_TARGETS)
        foreach(target IN LISTS targets)
            set_property(TARGET ${target} PROPERTY MSVC_RUNTIME_LIBRARY "${REPL_MSVC_RUNTIME_LIBRARY}")
        endforeach()
        get_property(children DIRECTORY "${directory}" PROPERTY SUBDIRECTORIES)
        foreach(child IN LISTS children)
            repl_set_msvc_runtime("${child}")
        endforeach()
    endfunction()
    repl_set_msvc_runtime("${CMAKE_CURRENT_SOURCE_DIR}")
endif()
