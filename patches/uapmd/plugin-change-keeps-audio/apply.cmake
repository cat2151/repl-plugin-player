find_package(Python3 REQUIRED COMPONENTS Interpreter)
set(plugin_change_keeps_audio_input "${REPL_PROJECT_ROOT}/target/shim/render-skip-restore/SequencerEngine.cpp")
set(plugin_change_keeps_audio_output "${REPL_PROJECT_ROOT}/target/shim/plugin-change-keeps-audio/SequencerEngine.cpp")
execute_process(COMMAND git -C "${UAPMD_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE plugin_change_keeps_audio_revision OUTPUT_STRIP_TRAILING_WHITESPACE)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${CMAKE_CURRENT_LIST_DIR}/generate.py")
execute_process(COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/generate.py"
    "${plugin_change_keeps_audio_input}" "${plugin_change_keeps_audio_output}" "${plugin_change_keeps_audio_revision}"
    RESULT_VARIABLE plugin_change_keeps_audio_result ERROR_VARIABLE plugin_change_keeps_audio_error)
get_target_property(plugin_change_keeps_audio_sources uapmd-engine SOURCES)
list(FIND plugin_change_keeps_audio_sources "${plugin_change_keeps_audio_input}" plugin_change_keeps_audio_position)
if(NOT plugin_change_keeps_audio_result EQUAL 0 OR plugin_change_keeps_audio_position EQUAL -1)
    message(FATAL_ERROR "plugin-change-keeps-audio: ${plugin_change_keeps_audio_input}: ${plugin_change_keeps_audio_error}; source index ${plugin_change_keeps_audio_position}; upstream ${plugin_change_keeps_audio_revision}; see ${CMAKE_CURRENT_LIST_DIR}/README.md")
endif()
list(REMOVE_AT plugin_change_keeps_audio_sources ${plugin_change_keeps_audio_position})
list(INSERT plugin_change_keeps_audio_sources ${plugin_change_keeps_audio_position} "${plugin_change_keeps_audio_output}")
set_property(TARGET uapmd-engine PROPERTY SOURCES "${plugin_change_keeps_audio_sources}")
