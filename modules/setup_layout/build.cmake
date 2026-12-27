# Both the native USB helper and ESP-IDF compile the same recovery buttons.
function(add_setup_layout target python)
    set(dir "${CMAKE_CURRENT_FUNCTION_LIST_DIR}")
    set(compiler "${dir}/../../hardware/main/updates/compile_layout.py")
    set(inputs "${dir}/../../src/defaults/pages/setup")
    file(GLOB files CONFIGURE_DEPENDS "${inputs}/*.json")
    set(header "${CMAKE_CURRENT_BINARY_DIR}/setup_defaults.h")
    add_custom_command(OUTPUT "${header}"
        COMMAND "${python}" -B "${compiler}" "${inputs}" "${header}"
        DEPENDS "${compiler}" ${files} VERBATIM)
    target_sources(${target} PRIVATE "${header}" "${dir}/setup_layout.cpp")
    target_include_directories(${target} PUBLIC "${dir}" "${CMAKE_CURRENT_BINARY_DIR}")
endfunction()
