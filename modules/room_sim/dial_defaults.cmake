# Both the native fixture and ESP-IDF compile the same source from public JSON.
if(CMAKE_SCRIPT_MODE_FILE)
    execute_process(COMMAND "${tool}" compile-dial "${defaults}"
        OUTPUT_VARIABLE source COMMAND_ERROR_IS_FATAL ANY)
    file(WRITE "${output}" "${source}")
    return()
endif()

function(add_dial_defaults target tool)
    set(defaults "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/../../src/defaults")
    set(output "${CMAKE_CURRENT_BINARY_DIR}/$<CONFIG>/dial_defaults.cpp")
    if(ARGC GREATER 2)
        # A separate target can exercise a sample wheel alongside the stock dial.
        set(defaults "${ARGV2}")
        set(output "${CMAKE_CURRENT_BINARY_DIR}/$<CONFIG>/${target}_defaults.cpp")
    elseif(PUCK_DIAL_DEFAULTS)
        set(defaults "${PUCK_DIAL_DEFAULTS}")
    endif()
    if(IS_DIRECTORY "${defaults}")
        include("${CMAKE_CURRENT_FUNCTION_LIST_DIR}/../room_config/page_sources.cmake")
        wheel_sources("${defaults}" inputs)
    else()
        set(inputs "${defaults}")
    endif()
    add_custom_command(OUTPUT "${output}"
        COMMAND "${CMAKE_COMMAND}" "-Dtool=${tool}" "-Ddefaults=${defaults}" "-Doutput=${output}"
            -P "${CMAKE_CURRENT_FUNCTION_LIST_FILE}"
        DEPENDS "${tool}" "${CMAKE_CURRENT_FUNCTION_LIST_FILE}" ${inputs}
        VERBATIM)
    target_sources(${target} PRIVATE "${output}")
endfunction()
