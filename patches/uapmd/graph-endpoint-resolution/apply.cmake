find_package(Python3 REQUIRED COMPONENTS Interpreter)
set(graph_endpoint_relative "src/sequencer/TimelineFacadeMixer.cpp")
set(graph_endpoint_input "${UAPMD_DIR}/source/uapmd-engine/${graph_endpoint_relative}")
set(graph_endpoint_output "${REPL_PROJECT_ROOT}/target/shim/graph-endpoint-resolution/TimelineFacadeMixer.cpp")
execute_process(COMMAND git -C "${UAPMD_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE graph_endpoint_revision OUTPUT_STRIP_TRAILING_WHITESPACE)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
    "${graph_endpoint_input}" "${CMAKE_CURRENT_LIST_DIR}/generate.py")
execute_process(COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/generate.py"
    "${graph_endpoint_input}" "${graph_endpoint_output}" "${graph_endpoint_revision}"
    RESULT_VARIABLE graph_endpoint_result ERROR_VARIABLE graph_endpoint_error)
if(NOT graph_endpoint_result EQUAL 0)
    message(FATAL_ERROR "${graph_endpoint_error}")
endif()
get_target_property(graph_endpoint_sources uapmd-engine SOURCES)
list(FIND graph_endpoint_sources "${graph_endpoint_relative}" graph_endpoint_position)
if(graph_endpoint_position EQUAL -1)
    message(FATAL_ERROR "graph-endpoint-resolution: ${graph_endpoint_input}: uapmd-engine source entry missing; upstream ${graph_endpoint_revision}; see ${CMAKE_CURRENT_LIST_DIR}/README.md")
endif()
list(REMOVE_AT graph_endpoint_sources ${graph_endpoint_position})
list(INSERT graph_endpoint_sources ${graph_endpoint_position} "${graph_endpoint_output}")
set_property(TARGET uapmd-engine PROPERTY SOURCES "${graph_endpoint_sources}")
get_filename_component(graph_endpoint_include "${graph_endpoint_input}" DIRECTORY)
set_property(SOURCE "${graph_endpoint_output}" TARGET_DIRECTORY uapmd-engine APPEND PROPERTY
    INCLUDE_DIRECTORIES "${graph_endpoint_include}")
