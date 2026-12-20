find_package(Python3 REQUIRED COMPONENTS Interpreter)
set(render_skip_restore_input "${REPL_PROJECT_ROOT}/target/shim/signal-activity/SequencerEngine.cpp")
set(render_skip_restore_output "${REPL_PROJECT_ROOT}/target/shim/render-skip-restore/SequencerEngine.cpp")
execute_process(COMMAND git -C "${UAPMD_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE render_skip_restore_revision OUTPUT_STRIP_TRAILING_WHITESPACE)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
    "${CMAKE_CURRENT_LIST_DIR}/generate.py" "${CMAKE_CURRENT_LIST_DIR}/skip_restore.hpp")
execute_process(COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/generate.py"
    "${render_skip_restore_input}" "${render_skip_restore_output}" "${render_skip_restore_revision}"
    RESULT_VARIABLE render_skip_restore_result ERROR_VARIABLE render_skip_restore_error)
get_target_property(render_skip_restore_sources uapmd-engine SOURCES)
list(FIND render_skip_restore_sources "${render_skip_restore_input}" render_skip_restore_position)
if(NOT render_skip_restore_result EQUAL 0 OR render_skip_restore_position EQUAL -1)
    message(FATAL_ERROR "render-skip-restore: ${render_skip_restore_input}: ${render_skip_restore_error}; source index ${render_skip_restore_position}; upstream ${render_skip_restore_revision}; see ${CMAKE_CURRENT_LIST_DIR}/integration.md")
endif()
list(REMOVE_AT render_skip_restore_sources ${render_skip_restore_position})
list(INSERT render_skip_restore_sources ${render_skip_restore_position} "${render_skip_restore_output}")
set_property(TARGET uapmd-engine PROPERTY SOURCES "${render_skip_restore_sources}")
