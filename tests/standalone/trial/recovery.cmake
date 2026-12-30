# This target is restricted to the separate emulator trial build tree.
idf_build_get_property(python PYTHON)
set(fixture "${CMAKE_BINARY_DIR}/fixtures")
execute_process(
    COMMAND "${python}" -B "${CMAKE_CURRENT_LIST_DIR}/certificates.py" "${fixture}"
    COMMAND_ERROR_IS_FATAL ANY)
list(APPEND sources "${CMAKE_CURRENT_LIST_DIR}/adapter.c")
list(APPEND features network-trial)
list(APPEND test_files "${fixture}/trial_ca.pem")
