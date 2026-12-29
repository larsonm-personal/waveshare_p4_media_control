add_executable(core_tests ../src/tests/core.cpp)
target_link_libraries(core_tests PRIVATE puck_core puck_runtime)
add_test(NAME puck_core_logic COMMAND core_tests)

add_executable(admin_access ../modules/local_admin/tests/test.cpp)
target_include_directories(admin_access PRIVATE ../modules/local_admin)
target_compile_features(admin_access PRIVATE cxx_std_20)
add_test(NAME temporary_admin_access COMMAND admin_access)

add_executable(room_worker_tests module_reuse/room_workers.cpp)
target_link_libraries(room_worker_tests PRIVATE room_workers)
add_test(NAME room_workers COMMAND room_worker_tests)

if(PUCK_CORE_ONLY)
    return()
endif()

add_executable(image_remote_tests ../modules/image_remote/tests/profile_test.cpp)
target_link_libraries(image_remote_tests PRIVATE image_remote)
if(TARGET image_remote_artwork)
    target_link_libraries(image_remote_tests PRIVATE image_remote_artwork)
    target_compile_definitions(image_remote_tests PRIVATE PUCK_TEST_ARTWORK=1)
endif()
add_test(NAME remote_geometry COMMAND image_remote_tests
    WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}/modules/image_remote/profiles")

if(Python3_Interpreter_FOUND AND Python3_VERSION VERSION_GREATER_EQUAL 3.11)
    add_test(NAME remote_database COMMAND "${CMAKE_COMMAND}" -E env
        "PUCK_REMOTE_CHECKER=$<TARGET_FILE:puck_remote_check>"
        "${Python3_EXECUTABLE}" -B -m unittest discover -s tests/desktop/remotes
        WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}")
    add_test(NAME offline_tools COMMAND "${CMAKE_COMMAND}" -E env
        "PUCK_REMOTE_CHECKER=$<TARGET_FILE:puck_remote_check>"
        "${Python3_EXECUTABLE}" -B -m unittest discover -s tests/tools
        WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}")
    if(TARGET puck_receiver)
        set_tests_properties(offline_tools PROPERTIES ENVIRONMENT "PUCK_RECEIVER=$<TARGET_FILE:puck_receiver>")
    endif()
    add_test(NAME dependency_pins COMMAND "${Python3_EXECUTABLE}" -B
        "${PROJECT_SOURCE_DIR}/third_party/deps.py" check)
    add_test(NAME dependency_tools COMMAND "${Python3_EXECUTABLE}" -B -m unittest discover
        -s "${PROJECT_SOURCE_DIR}/third_party/tests")
endif()

set(example "${PROJECT_SOURCE_DIR}/config.example.json")
set(switch_example "${PROJECT_SOURCE_DIR}/docs/examples/switch-scenes.proposal.json")
add_subdirectory(config)

if(PUCK_PLAN_ONLY)
    return()
endif()

add_subdirectory(module_reuse)

add_executable(face_example ../src/tests/press_release.cpp)
target_link_libraries(face_example PRIVATE puck_face)
add_test(NAME face_press_release COMMAND face_example)

add_executable(live_display desktop/live_display.cpp)
target_link_libraries(live_display PRIVATE live_room)
add_test(NAME live_display COMMAND live_display)

# Timings are opt-in and never gate the normal test suite.
add_executable(puck_bench EXCLUDE_FROM_ALL desktop/bench.cpp)
target_link_libraries(puck_bench PRIVATE live_room)
add_executable(puck_trace EXCLUDE_FROM_ALL migration/trace.cpp)
target_link_libraries(puck_trace PRIVATE live_room)

if(TARGET image_remote_artwork)
    add_executable(regions_compare ../modules/image_remote/tests/profile_test.cpp)
    target_compile_definitions(regions_compare PRIVATE PUCK_TEST_ARTWORK=1 PROFILE_TEST_ADAPTER="regions.h")
    target_include_directories(regions_compare PRIVATE migration)
    target_link_libraries(regions_compare PRIVATE live_room image_remote_artwork)
    add_test(NAME regions_compare COMMAND regions_compare
        WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}/modules/image_remote/profiles")
endif()

add_executable(sequence_variations migration/sequence_variations.cpp)
target_link_libraries(sequence_variations PRIVATE live_room)
add_test(NAME sequence_variations COMMAND sequence_variations)

add_executable(sequence_compare ../modules/sequencer/tests/sequence_test.cpp)
target_compile_definitions(sequence_compare PRIVATE SEQUENCE_TEST_ADAPTER="sequence_compare.h")
target_include_directories(sequence_compare PRIVATE migration)
target_link_libraries(sequence_compare PRIVATE live_room)
add_test(NAME sequence_compare COMMAND sequence_compare)
add_executable(room_compare module_reuse/room_workers.cpp)
target_compile_definitions(room_compare PRIVATE ROOM_TEST_ADAPTER="room_compare.h")
target_include_directories(room_compare PRIVATE migration)
target_link_libraries(room_compare PRIVATE live_room)
add_test(NAME room_compare COMMAND room_compare)

add_executable(receiver_adapter migration/receiver.cpp)
target_link_libraries(receiver_adapter PRIVATE live_room)
add_test(NAME receiver_adapter COMMAND receiver_adapter)

add_executable(session_tests migration/layout.c migration/session.cpp)
target_compile_features(session_tests PRIVATE c_std_11)
target_link_libraries(session_tests PRIVATE live_room)
add_test(NAME controller_session COMMAND session_tests)

add_executable(session_reentry migration/reentry.cpp)
target_compile_features(session_reentry PRIVATE cxx_std_20)
target_link_libraries(session_reentry PRIVATE live_room)
add_test(NAME session_reentry COMMAND session_reentry)
set_tests_properties(session_reentry PROPERTIES TIMEOUT 20)

add_executable(picture_compare migration/pictures.cpp)
target_link_libraries(picture_compare PRIVATE live_room dial_vectors)
add_test(NAME picture_compare COMMAND picture_compare)
set_tests_properties(picture_compare PROPERTIES TIMEOUT 120)

add_executable(frame_contract migration/frame_contract.cpp)
target_link_libraries(frame_contract PRIVATE live_room)
add_test(NAME frame_contract COMMAND frame_contract)

add_executable(handset_contacts migration/contacts.cpp)
target_link_libraries(handset_contacts PRIVATE live_room)
add_test(NAME handset_contacts COMMAND handset_contacts)

add_executable(worker_order migration/worker.cpp ../hardware/main/room/equipment.cpp)
target_compile_features(worker_order PRIVATE cxx_std_20)
target_include_directories(worker_order PRIVATE migration/rtos ../hardware/main/room ../modules/local_admin ../modules/lan)
target_link_libraries(worker_order PRIVATE live_room)
add_test(NAME worker_order COMMAND worker_order)
set_tests_properties(worker_order PROPERTIES TIMEOUT 30)

add_executable(page_compare migration/page_inputs.cpp)
target_link_libraries(page_compare PRIVATE live_room)
add_test(NAME page_compare COMMAND page_compare)

add_executable(gesture_compare migration/gesture.cpp)
target_link_libraries(gesture_compare PRIVATE live_room)
add_test(NAME gesture_compare COMMAND gesture_compare)

add_executable(route_compare migration/routing.cpp)
target_link_libraries(route_compare PRIVATE live_room)
add_test(NAME route_compare COMMAND route_compare)

add_executable(direct_replay migration/direct.cpp)
target_link_libraries(direct_replay PRIVATE live_room)
add_test(NAME direct_replay COMMAND direct_replay)

add_executable(level_replay migration/level.cpp)
target_link_libraries(level_replay PRIVATE live_room)
add_test(NAME level_replay COMMAND level_replay "${CMAKE_CURRENT_SOURCE_DIR}/migration/level.txt")

add_library(dial_surface ../src/tests/surface.cpp)
target_include_directories(dial_surface PUBLIC ../src/tests)
target_link_libraries(dial_surface PUBLIC puck_face)
set(dial_sources ../src/tests/dial_fixture.cpp ../modules/room_sim/demo_dial.cpp)
add_library(dial_fixture ../src/tests/dial_fixture.cpp)
include(../modules/room_sim/dial_defaults.cmake)
target_link_libraries(dial_fixture PUBLIC dial_surface factory_dial)
add_executable(dial_trace ../src/tests/trace.cpp)
target_link_libraries(dial_trace PRIVATE dial_fixture)
add_test(NAME dial_trace COMMAND dial_trace)

add_executable(hid_display_trace hid_display/trace.cpp)
target_link_libraries(hid_display_trace PRIVATE dial_surface hid_sim)
add_test(NAME hid_display_trace COMMAND hid_display_trace)

add_executable(scene_hosts desktop/scene_hosts.cpp)
target_link_libraries(scene_hosts PRIVATE simulated_room dial_fixture)
add_test(NAME scene_hosts COMMAND scene_hosts)

set(ir_example "${PROJECT_SOURCE_DIR}/ir-buttons.example.json")
add_executable(ir_preview desktop/ir_preview.cpp ${dial_sources})
add_dial_defaults(ir_preview "$<TARGET_FILE:puck_config>" "${ir_example}")
target_link_libraries(ir_preview PRIVATE simulated_room dial_surface)
add_test(NAME ir_preview COMMAND ir_preview "${ir_example}")

add_executable(scene_draft_tests desktop/scene_draft.cpp)
target_link_libraries(scene_draft_tests PRIVATE simulated_room factory_dial)
add_test(NAME scene_draft COMMAND scene_draft_tests)

add_executable(denon_display_trace denon_display/trace.cpp denon_display/monitor.cpp)
target_include_directories(denon_display_trace PRIVATE ../modules/denon/tests)
target_link_libraries(denon_display_trace PRIVATE denon_face dial_surface)
add_test(NAME denon_display_trace COMMAND denon_display_trace)

add_executable(denon_step_trace denon_display/step/step_trace.cpp)
target_link_libraries(denon_step_trace PRIVATE denon_face dial_surface)
add_test(NAME denon_step_trace COMMAND denon_step_trace)

add_executable(puck_tests
    desktop/simulator/simulator.cpp
    desktop/simulator/denon.cpp
    desktop/simulator/hid.cpp
    desktop/simulator/home_assistant.cpp
    desktop/simulator/ir.cpp
    desktop/simulator/pages.cpp
    desktop/simulator/players.cpp
    desktop/simulator/scenes.cpp)
target_link_libraries(puck_tests PRIVATE simulator)
target_compile_definitions(puck_tests PRIVATE PUCK_CAPTURE_DIR="${PROJECT_BINARY_DIR}")
add_test(NAME puck_tests COMMAND puck_tests WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}")

add_executable(launch_tests desktop/launch.cpp)
target_link_libraries(launch_tests PRIVATE simulator)
add_test(NAME launch_options COMMAND launch_tests)

add_executable(page_tests desktop/page_bindings.cpp)
target_link_libraries(page_tests PRIVATE simulator)
add_test(NAME page_bindings COMMAND page_tests "${example}" "${PROJECT_SOURCE_DIR}/docs/examples/shield-keypad.json")

add_executable(output_tests desktop/output_log.cpp)
target_link_libraries(output_tests PRIVATE simulator)
add_test(NAME output_log COMMAND output_tests "${switch_example}")

add_executable(ha_switch_tests desktop/ha_switches.cpp)
target_link_libraries(ha_switch_tests PRIVATE ha_client ha_switches config_store)
if(WIN32)
    target_link_libraries(ha_switch_tests PRIVATE ha_switch_writer)
endif()
add_test(NAME ha_switch_feedback COMMAND ha_switch_tests)

if(Python3_Interpreter_FOUND AND Python3_VERSION VERSION_GREATER_EQUAL 3.11)
    add_test(NAME maintenance_layout COMMAND "${Python3_EXECUTABLE}" -B -m unittest discover
        -s tests/config -p test_maintenance.py WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}")
    include(../modules/closet_ir/tests/pack_fixture.cmake)
    add_executable(ir_home desktop/ir_home.cpp)
    add_ir_fixture(ir_home "${Python3_EXECUTABLE}")
    target_link_libraries(ir_home PRIVATE dial_surface)
    add_test(NAME ir_home COMMAND ir_home)

    add_test(NAME cast_display COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/cast_display.py" "$<TARGET_FILE:puck_tests>")
    add_test(NAME heos_display COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/heos_display.py" "$<TARGET_FILE:puck_tests>")
    add_test(NAME disc_display COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/disc_display.py" "$<TARGET_FILE:puck_tests>")
    add_test(NAME ir_finder COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/ir_menu.py")
endif()

include(desktop/clients.cmake)

if(WIN32 AND Python3_Interpreter_FOUND)
    add_executable(scene_shutdown desktop/integration/scene_shutdown.cpp)
    target_link_libraries(scene_shutdown PRIVATE room_workers config_store denon_windows ha_switch_writer)
    add_test(NAME local_scene_shutdown COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/scene_shutdown.py" "$<TARGET_FILE:scene_shutdown>")
    add_test(NAME denon_step COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/denon_step.py" "$<TARGET_FILE:puck>")
    add_test(NAME local_ha COMMAND "${Python3_EXECUTABLE}"
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/mock_ha.py" "$<TARGET_FILE:puck_tests>")
    add_test(NAME local_ha_switches COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/desktop/integration/mock_switches.py" "$<TARGET_FILE:ha_switch_tests>")
endif()
