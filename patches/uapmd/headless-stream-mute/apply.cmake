find_package(Python3 REQUIRED COMPONENTS Interpreter)
set(stream_mute_input "${REPL_PROJECT_ROOT}/target/shim/playback-only-device/MiniAudioIODevice.cpp")
set(stream_mute_header "${CPM_PACKAGE_miniaudio_SOURCE_DIR}/miniaudio.h")
set(stream_mute_dir "${REPL_PROJECT_ROOT}/target/shim/headless-stream-mute")
set(stream_mute_source "${stream_mute_dir}/MiniAudioIODevice.cpp")
execute_process(COMMAND git -C "${UAPMD_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE stream_mute_revision OUTPUT_STRIP_TRAILING_WHITESPACE)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
    "${stream_mute_input}" "${stream_mute_header}" "${CMAKE_CURRENT_LIST_DIR}/generate.py")
execute_process(COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/generate.py"
    "${stream_mute_input}" "${stream_mute_header}" "${stream_mute_dir}" "${stream_mute_revision}"
    RESULT_VARIABLE stream_mute_result ERROR_VARIABLE stream_mute_error)
get_target_property(stream_mute_sources uapmd-engine SOURCES)
list(FIND stream_mute_sources "${stream_mute_input}" stream_mute_position)
if(NOT stream_mute_result EQUAL 0 OR stream_mute_position EQUAL -1)
    message(FATAL_ERROR "headless-stream-mute: ${stream_mute_input}, ${stream_mute_header}: ${stream_mute_error}; source index ${stream_mute_position} (include after playback-only-device); upstream ${stream_mute_revision}; see ${CMAKE_CURRENT_LIST_DIR}/README.md")
endif()
list(REMOVE_AT stream_mute_sources ${stream_mute_position})
list(INSERT stream_mute_sources ${stream_mute_position} "${stream_mute_source}")
set_property(TARGET uapmd-engine PROPERTY SOURCES "${stream_mute_sources}")
set_property(SOURCE "${stream_mute_source}" TARGET_DIRECTORY uapmd-engine APPEND PROPERTY
    INCLUDE_DIRECTORIES "${CMAKE_CURRENT_LIST_DIR}")
