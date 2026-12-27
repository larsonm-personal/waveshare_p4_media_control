# Use the host tool so firmware and desktop get the same validated plan.
execute_process(COMMAND "${tool}" switches "${example}" --cpp
    OUTPUT_VARIABLE header COMMAND_ERROR_IS_FATAL ANY)
file(WRITE "${output}" "${header}")
