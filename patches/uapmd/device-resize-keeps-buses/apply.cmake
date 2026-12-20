find_package(Python3 REQUIRED COMPONENTS Interpreter)
set(device_resize_input "${REPL_PROJECT_ROOT}/target/shim/master-scope/RealtimeSequencer.cpp")
set(device_resize_output "${REPL_PROJECT_ROOT}/target/shim/device-resize-keeps-buses/RealtimeSequencer.cpp")
execute_process(COMMAND git -C "${UAPMD_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE device_resize_revision OUTPUT_STRIP_TRAILING_WHITESPACE)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
    "${device_resize_input}" "${CMAKE_CURRENT_LIST_DIR}/generate.py")
execute_process(COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/generate.py"
    "${device_resize_input}" "${device_resize_output}" "${device_resize_revision}"
    RESULT_VARIABLE device_resize_result ERROR_VARIABLE device_resize_error)
get_target_property(device_resize_sources uapmd-engine SOURCES)
list(FIND device_resize_sources "${device_resize_input}" device_resize_position)
if(NOT device_resize_result EQUAL 0 OR device_resize_position EQUAL -1)
    message(FATAL_ERROR "device-resize-keeps-buses: ${device_resize_input}: ${device_resize_error}; source index ${device_resize_position} (include after master-scope); upstream ${device_resize_revision}; see ${CMAKE_CURRENT_LIST_DIR}/README.md")
endif()
list(REMOVE_AT device_resize_sources ${device_resize_position})
list(INSERT device_resize_sources ${device_resize_position} "${device_resize_output}")
set_property(TARGET uapmd-engine PROPERTY SOURCES "${device_resize_sources}")
