find_package(Python3 REQUIRED COMPONENTS Interpreter)
set(catalog_swap_input "${REPL_PROJECT_ROOT}/target/shim/catalog-cache-startup")
set(catalog_swap_output "${REPL_PROJECT_ROOT}/target/shim/catalog-swap-on-main")
execute_process(COMMAND git -C "${UAPMD_DIR}" rev-parse HEAD
    OUTPUT_VARIABLE catalog_swap_revision OUTPUT_STRIP_TRAILING_WHITESPACE)
set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${CMAKE_CURRENT_LIST_DIR}/generate.py")
execute_process(COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_LIST_DIR}/generate.py"
    "${catalog_swap_input}" "${catalog_swap_output}" "${catalog_swap_revision}"
    RESULT_VARIABLE catalog_swap_result ERROR_VARIABLE catalog_swap_error)
get_target_property(catalog_swap_sources uapmd-plugin-hosting SOURCES)
list(FIND catalog_swap_sources "${catalog_swap_input}/RemidyAudioPluginHost.cpp" catalog_swap_position)
if(NOT catalog_swap_result EQUAL 0 OR catalog_swap_position EQUAL -1)
    message(FATAL_ERROR "catalog-swap-on-main: ${catalog_swap_input}: ${catalog_swap_error}; source index ${catalog_swap_position}; upstream ${catalog_swap_revision}; see ${CMAKE_CURRENT_LIST_DIR}/README.md")
endif()
list(REMOVE_AT catalog_swap_sources ${catalog_swap_position})
list(INSERT catalog_swap_sources ${catalog_swap_position} "${catalog_swap_output}/RemidyAudioPluginHost.cpp")
set_property(TARGET uapmd-plugin-hosting PROPERTY SOURCES "${catalog_swap_sources}")
