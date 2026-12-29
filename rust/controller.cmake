# The SDK still owns startup, component dependencies and the final GCC link.
# Demos can render without linking any receiver or equipment adapters.
function(puck_link_controller consumer interpreter target)
    set(src "${CMAKE_CURRENT_FUNCTION_LIST_DIR}")
    if(NOT interpreter)
        message(FATAL_ERROR "The controller requires Python 3.11 or later")
    endif()
    set(base "${CMAKE_BINARY_DIR}/controller/${target}")
    set(out "${base}/$<CONFIG>")
    set(lib "${CMAKE_STATIC_LIBRARY_PREFIX}puck_ffi${CMAKE_STATIC_LIBRARY_SUFFIX}")
    file(GLOB_RECURSE inputs CONFIGURE_DEPENDS
        "${src}/app/*.rs" "${src}/libs/*.rs" "${src}/app/Cargo.toml" "${src}/libs/Cargo.toml"
        "${src}/bindings/*.py" "${src}/bindings/*.in" "${src}/bindings/*.json")
    list(APPEND inputs "${src}/Cargo.toml" "${src}/Cargo.lock" "${src}/rust-toolchain.toml"
        "${src}/compile.py")
    # A deleted module or dependency must invalidate a previous successful build.
    file(GENERATE OUTPUT "${base}/inputs.txt" CONTENT "${inputs}")
    add_custom_command(OUTPUT "${out}/complete.stamp"
        BYPRODUCTS "${out}/${lib}" "${out}/puck_transport.hpp" "${out}/puck_documents.hpp" "${out}/puck_switches.inc" "${out}/puck_style.inc" "${out}/puck_goals.inc" "${out}/puck_controls.inc" "${out}/puck_content.inc" "${out}/puck_actions.inc" "${out}/puck_files.inc" "${out}/puck_keyboard.inc" "${out}/puck_session.hpp" "${out}/puck_abi.h" "${out}/puck_avr.inc" "${out}/puck_scene.inc" "${out}/puck_paint.inc" "${out}/puck_pages.inc" "${out}/puck_menu.inc" "${out}/puck_shortcut.inc" "${out}/abi.json"
        COMMAND "${interpreter}" -B "${src}/compile.py" "${out}" "${lib}" "${target}"
        DEPENDS ${inputs} "${base}/inputs.txt" VERBATIM
        COMMENT "Building the shared Rust controller (${target})")
    add_custom_target(puck_controller
        COMMAND "${interpreter}" -B "${src}/compile.py" --check "${out}" "${lib}" "${target}"
        DEPENDS "${out}/complete.stamp" VERBATIM)
    add_dependencies(${consumer} puck_controller)
    get_target_property(kind ${consumer} TYPE)
    set(scope PUBLIC)
    if(kind STREQUAL "INTERFACE_LIBRARY")
        set(scope INTERFACE)
    endif()
    target_include_directories(${consumer} ${scope} "${out}")
    if(NOT target MATCHES "(^|-)host$")
        # The staticlib also contains Rust compiler helpers. Resolve pending
        # C/C++ runtime references (including __popcountsi2 and __bswapsi2)
        # with the IDF multilib before scanning those archive members.
        target_link_libraries(${consumer} PUBLIC -lc -lm -lgcc)
    endif()
    target_link_libraries(${consumer} ${scope} "${out}/${lib}")
    if(NOT target STREQUAL "host" AND NOT target MATCHES "^display-")
        # IDF scans libmain before the Rust archive. Pull the one reverse
        # binding by name, without retaining unrelated component members.
        target_link_options(${consumer} INTERFACE "-Wl,-u,pk_avr_eval")
    endif()
endfunction()
