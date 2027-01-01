function(puck_link_rust package)
    puck_link_rust_in("${CMAKE_CURRENT_FUNCTION_LIST_DIR}/.." "${package}" ${ARGN})
endfunction()

# Optional SDK probes keep their dependency locks outside the product workspace.
function(puck_link_rust_in workspace package)
    # ESP-IDF owns startup and the final ELF. Cargo owns the application,
    # dependency graph, static web assets and the target's standard library.
    get_filename_component(rust "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/.." ABSOLUTE)
    file(READ "${rust}/../third_party/versions.json" pins)
    string(JSON toolchain GET "${pins}" rust firmware)
    string(JSON target GET "${pins}" rust targets 0)
    idf_build_get_property(python PYTHON)
    find_program(cargo cargo REQUIRED)
    list(JOIN ARGN "," selected)
    file(CONFIGURE OUTPUT "${CMAKE_BINARY_DIR}/puck-features.txt" CONTENT "@selected@\n" @ONLY)
    # The Rust libc crate defaults to newlib. Picolibc assigns different
    # values to O_CREAT, O_TRUNC and O_APPEND. Build std with the same ABI
    # as the IDF VFS or replacing an existing file can append to it instead.
    set(libc_flags)
    if(CONFIG_LIBC_PICOLIBC)
        list(APPEND libc_flags --config "target.${target}.rustflags=['--cfg','espidf_picolibc']")
    endif()
    set(out "${CMAKE_BINARY_DIR}/rust")
    string(REPLACE "-" "_" library "${package}")
    set(archive "${out}/${target}/release/lib${library}.a")
    # Let Cargo track include_str!, build script inputs, cfgs and changes to
    # generated assets. Ninja restat avoids relinking an unchanged archive.
    add_custom_target(puck_firmware
        BYPRODUCTS "${archive}"
        COMMAND "${CMAKE_COMMAND}" -E env "PUCK_PYTHON=${python}" "PUCK_LVGL_SOURCE=${lvgl_dir}"
            "CARGO_TARGET_DIR=${out}" "${CMAKE_COMMAND}" -P "${rust}/../src/build_info.cmake" --
            "${cargo}" "+${toolchain}" build ${libc_flags} --locked --release
            -p "${package}" --lib --features "${selected}" --target "${target}"
            -Z build-std=std,panic_abort -Z build-std-features=backtrace-trace-only
        WORKING_DIRECTORY "${workspace}" VERBATIM)
    add_dependencies(${COMPONENT_LIB} puck_firmware)
    # Put the application before IDF's archives. At the end of its link line
    # the adapter objects referencing Rust callbacks would already be skipped.
    target_link_options(${COMPONENT_LIB} INTERFACE "-Wl,-u,app_main" "${archive}")
    set_property(TARGET ${COMPONENT_LIB} APPEND PROPERTY INTERFACE_LINK_DEPENDS "${archive}")
endfunction()

# The target selects which public Rust declarations its C adapter sees.
function(puck_sdk_headers scope)
    idf_build_get_property(python PYTHON)
    set(out "${CMAKE_CURRENT_BINARY_DIR}")
    set(outputs "${out}/media_sdk.h")
    if(scope STREQUAL "product" OR scope STREQUAL "panel")
        list(APPEND outputs "${out}/media_fonts.inc")
    endif()
    add_custom_target(puck_sdk_bindings BYPRODUCTS ${outputs}
        COMMAND "${python}" -B "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/generate.py" "${out}" --scope "${scope}"
        VERBATIM)
    target_include_directories(${COMPONENT_LIB} PRIVATE "${out}")
    add_dependencies(puck_firmware puck_sdk_bindings)
endfunction()
