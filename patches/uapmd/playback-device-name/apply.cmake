find_package(Python3 REQUIRED COMPONENTS Interpreter)
set(device_name_input "${REPL_PROJECT_ROOT}/target/shim/headless-stream-mute/MiniAudioIODevice.cpp")
set(device_name_output "${REPL_PROJECT_ROOT}/target/shim/playback-device-name/MiniAudioIODevice.cpp")
execute_process(COMMAND git -C "${UAPMD_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE device_name_revision OUTPUT_STRIP_TRAILING_WHITESPACE)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
    "${device_name_input}" "${CMAKE_CURRENT_LIST_DIR}/generate.py" "${CMAKE_CURRENT_LIST_DIR}/device_name.hpp")
execute_process(COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/generate.py"
    "${device_name_input}" "${device_name_output}" "${device_name_revision}"
    RESULT_VARIABLE device_name_result ERROR_VARIABLE device_name_error)
get_target_property(device_name_sources uapmd-engine SOURCES)
list(FIND device_name_sources "${device_name_input}" device_name_position)
if(NOT device_name_result EQUAL 0 OR device_name_position EQUAL -1)
    message(FATAL_ERROR "playback-device-name: ${device_name_input}: ${device_name_error}; source index ${device_name_position} (include after headless-stream-mute); upstream ${device_name_revision}; see ${CMAKE_CURRENT_LIST_DIR}/README.md")
endif()
list(REMOVE_AT device_name_sources ${device_name_position})
list(INSERT device_name_sources ${device_name_position} "${device_name_output}")
set_property(TARGET uapmd-engine PROPERTY SOURCES "${device_name_sources}")
get_property(device_name_includes SOURCE "${device_name_input}" TARGET_DIRECTORY uapmd-engine PROPERTY INCLUDE_DIRECTORIES)
get_filename_component(device_name_input_dir "${device_name_input}" DIRECTORY)
set_property(SOURCE "${device_name_output}" TARGET_DIRECTORY uapmd-engine APPEND PROPERTY
    INCLUDE_DIRECTORIES "${device_name_includes}" "${device_name_input_dir}")
