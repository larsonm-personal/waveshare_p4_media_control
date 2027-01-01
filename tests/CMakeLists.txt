# Pure Rust suites cover both the board-independent core and the current
# feature selection. Use the pinned toolchain from rust/rust-toolchain.toml.
add_test(NAME rust_workspace COMMAND ${cargo} test --locked --no-fail-fast ${packages} WORKING_DIRECTORY "${workspace}")
add_test(NAME rust_boundaries COMMAND "${Python3_EXECUTABLE}" -B "${PROJECT_SOURCE_DIR}/rust/check.py" --graph-only)
add_test(NAME sdk_headers COMMAND "${Python3_EXECUTABLE}" -B "${CMAKE_CURRENT_SOURCE_DIR}/migration/drift.py")
if(PUCK_CORE_ONLY)
    return()
endif()
if(Python3_Interpreter_FOUND AND Python3_VERSION VERSION_GREATER_EQUAL 3.11)
    add_test(NAME remote_database COMMAND "${CMAKE_COMMAND}" -E env
        "PUCK_REMOTE_CHECKER=${bin}/puck_remote_check${exe}"
        "${Python3_EXECUTABLE}" -B -m unittest discover -s tests/desktop/remotes
        WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}")
    add_test(NAME offline_tools COMMAND "${CMAKE_COMMAND}" -E env
        "PUCK_REMOTE_CHECKER=${bin}/puck_remote_check${exe}"
        "${Python3_EXECUTABLE}" -B -m unittest discover -s tests/tools
        WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}")
    if(TARGET puck_receiver)
        set_tests_properties(offline_tools PROPERTIES ENVIRONMENT "PUCK_RECEIVER=${bin}/puck_receiver${exe}")
    endif()
    add_test(NAME dependency_pins COMMAND "${Python3_EXECUTABLE}" -B
        "${PROJECT_SOURCE_DIR}/third_party/deps.py" check)
    add_test(NAME dependency_tools COMMAND "${Python3_EXECUTABLE}" -B -m unittest discover
        -s "${PROJECT_SOURCE_DIR}/third_party/tests")
endif()

set(example "${PROJECT_SOURCE_DIR}/config.example.json")
set(switch_example "${PROJECT_SOURCE_DIR}/docs/examples/switch-scenes.proposal.json")
add_subdirectory(config)
if(NOT graphics)
    return()
endif()

# These tests exercise the same scripts as Webmin and the firmware trials.
# Node is optional for a host build. The fixtures use Promise.withResolvers.
find_program(PUCK_NODE NAMES node nodejs)
if(PUCK_NODE)
    execute_process(COMMAND "${PUCK_NODE}" --version OUTPUT_VARIABLE node_version)
    string(REGEX MATCH "[0-9]+" node_major "${node_version}")
    if(node_major GREATER_EQUAL 22)
        foreach(name IN ITEMS dashboard feed firmware guide knob pages portal room)
            add_test(NAME webmin_${name} COMMAND "${PUCK_NODE}"
                "${PROJECT_SOURCE_DIR}/modules/local_admin/tests/check_${name}.mjs")
        endforeach()
        add_test(NAME endurance_interrupt COMMAND "${PUCK_NODE}"
            "${CMAKE_CURRENT_SOURCE_DIR}/standalone/check_interrupt.mjs")
        add_test(NAME endurance_record COMMAND "${PUCK_NODE}"
            "${CMAKE_CURRENT_SOURCE_DIR}/standalone/trial/check_record.mjs")
        add_test(NAME endurance_capacity COMMAND "${PUCK_NODE}"
            "${CMAKE_CURRENT_SOURCE_DIR}/standalone/trial/check_capacity.mjs")
    endif()
endif()

foreach(name IN ITEMS dial_trace denon_display_trace denon_step_trace hid_display_trace puck_tests)
    add_test(NAME ${name} COMMAND "${bin}/${name}${exe}" WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}")
endforeach()
add_test(NAME face_press_release COMMAND ${cargo} run --locked -p puck-panel --features graphics
         --example press_release WORKING_DIRECTORY "${workspace}")
add_test(NAME closet_ir_pack_lookup COMMAND "${bin}/ir_pack_tests${exe}")
add_test(NAME ir_home COMMAND "${bin}/ir_pack_tests${exe}" --home)
if(PUCK_BEAMHOUND)
    add_test(NAME ir_picker COMMAND "${bin}/ir_picker_tests${exe}")
endif()
if(WIN32 AND DENON_BUILD_EXAMPLES)
    add_test(NAME denon_http COMMAND "${Python3_EXECUTABLE}" -B
        "${PROJECT_SOURCE_DIR}/modules/denon/tests/http_test.py"
        "${bin}/denon_read${exe}" "${bin}/denon_set${exe}")
endif()

add_test(NAME cast_display COMMAND "${Python3_EXECUTABLE}" -B
    "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/cast_display.py" "${bin}/puck_tests${exe}")
add_test(NAME heos_display COMMAND "${Python3_EXECUTABLE}" -B
    "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/heos_display.py" "${bin}/puck_tests${exe}")
add_test(NAME disc_display COMMAND "${Python3_EXECUTABLE}" -B
    "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/disc_display.py" "${bin}/puck_tests${exe}")
add_test(NAME ir_finder COMMAND "${Python3_EXECUTABLE}" -B
    "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/ir_menu.py")
include(desktop/clients.cmake)
if(WIN32)
    add_test(NAME ha_switch_feedback COMMAND "${bin}/ha_switch_tests${exe}")
    add_test(NAME local_scene_shutdown COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/scene_shutdown.py" "${bin}/scene_shutdown${exe}")
    add_test(NAME denon_step COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/denon_step.py" "${bin}/puck${exe}")
    add_test(NAME local_ha COMMAND "${Python3_EXECUTABLE}"
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/mock_ha.py" "${bin}/puck_tests${exe}")
    add_test(NAME local_ha_switches COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/mock_switches.py" "${bin}/ha_switch_tests${exe}")
endif()
