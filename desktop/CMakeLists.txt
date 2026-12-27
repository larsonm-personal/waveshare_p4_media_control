# Only the host tools edit local files. The room parser also builds on the P4.
add_library(config_store config/config_store.cpp config/switch_settings.cpp)
target_include_directories(config_store PUBLIC .)
target_link_libraries(config_store PUBLIC room_config PRIVATE ha_links)
add_executable(puck_config config/config_tool.cpp config/dial_defaults.cpp)
target_link_libraries(puck_config PRIVATE config_store ha_links wheel_documents)

add_subdirectory(remotes)

# The console and dial share a room with no live transports.
add_library(simulated_room simulator/room.cpp ir/ir_browser.cpp)
target_link_libraries(simulated_room PUBLIC config_store room_sim)
add_executable(puck_plan simulator/plan.cpp)
target_link_libraries(puck_plan PRIVATE simulated_room wheel_documents)

if(PUCK_PLAN_ONLY)
    return()
endif()

add_library(ha_client home_assistant/ha_config.cpp)
target_include_directories(ha_client PUBLIC .)
target_link_libraries(ha_client PUBLIC ha_links ha_observer)
if(WIN32)
    target_sources(ha_client PRIVATE home_assistant/home_assistant.cpp)
    target_compile_definitions(ha_client PRIVATE UNICODE _UNICODE WIN32_LEAN_AND_MEAN NOMINMAX)
    target_link_libraries(ha_client PRIVATE winhttp)

    # Only the loopback tests link service calls. The observer remains read-only.
    add_library(ha_switch_writer home_assistant/switch_action.cpp)
    target_link_libraries(ha_switch_writer PUBLIC ha_client ha_switches)
endif()

# Both native display fixtures and the Bluetooth demo run the compiled dial.
include(../modules/room_sim/dial_defaults.cmake)
add_library(factory_dial ../modules/room_sim/demo_dial.cpp)
add_dial_defaults(factory_dial "$<TARGET_FILE:puck_config>")
target_link_libraries(factory_dial PUBLIC room_sim)
add_subdirectory(../modules/hid_sim hid_sim)

# The native viewer and offline P4 review share one timeline and expiry policy.
add_library(denon_trace denon/denon_trace.cpp denon/denon_view.cpp)
target_include_directories(denon_trace PUBLIC .)
target_link_libraries(denon_trace PUBLIC denon_face PRIVATE nlohmann_json::nlohmann_json)

add_library(simulator
    denon/denon_demo.cpp
    denon/denon_trial.cpp
    hid/hid_demo.cpp
    home_assistant/observe.cpp
    panel/buttons.cpp
    panel/display.cpp
    panel/panel.cpp
    players/player_view.cpp
    players/room_view.cpp
    players/shield_remote.cpp
    players/tv_view.cpp
    windows/launch.cpp)
target_link_libraries(simulator PUBLIC denon_trace simulated_room puck_face ha_client volume_dial hid_sim)

if(PUCK_BEAMHOUND)
    target_sources(simulator PRIVATE ir/picker_menu.cpp)
    target_compile_definitions(simulator PUBLIC PUCK_BEAMHOUND)
    target_link_libraries(simulator PRIVATE ir_picker)
endif()

if(WIN32)
    target_compile_definitions(simulator PRIVATE UNICODE _UNICODE WIN32_LEAN_AND_MEAN NOMINMAX)
    add_executable(puck WIN32 windows/main.cpp windows/startup.cpp windows/output_pane.cpp)
    target_compile_definitions(puck PRIVATE UNICODE _UNICODE WIN32_LEAN_AND_MEAN NOMINMAX)
    target_link_libraries(puck PRIVATE simulator denon_windows shell32)
    add_executable(puck_usb room_pc/native/usb_documents.cpp)
    include(../modules/setup_layout/build.cmake)
    find_package(Python3 COMPONENTS Interpreter REQUIRED)
    add_library(setup_layout STATIC)
    add_setup_layout(setup_layout "${Python3_EXECUTABLE}")
    target_link_libraries(setup_layout PUBLIC switch_config)
    target_link_libraries(puck_usb PRIVATE wheel_documents ha_links setup_layout)
    include(../modules/live_room/sources.cmake)
    add_executable(puck_room room_pc/native/live_dial.cpp ${live_room_sources})
    add_dependencies(puck_usb puck_remote_check)
    add_dependencies(puck_room puck_usb)
    target_include_directories(puck_room PRIVATE ../modules/live_room)
    target_link_libraries(puck_room PRIVATE image_remote wheel_documents room_panel volume_dial dial_vectors)
    set(fonts "${lvgl_SOURCE_DIR}/scripts/built_in_font")
    configure_file("${fonts}/FontAwesome5-Solid+Brands+Regular.woff" room_pc/dial-icons.woff COPYONLY)
    configure_file("${fonts}/Montserrat-Medium.ttf" room_pc/Montserrat-Medium.ttf COPYONLY)

    add_executable(puck_receiver denon/pc_status.cpp)
    target_link_libraries(puck_receiver PRIVATE denon_windows denon_trace volume_dial nlohmann_json::nlohmann_json)
endif()

if(Python3_Interpreter_FOUND AND Python3_VERSION VERSION_GREATER_EQUAL 3.11)
    # Opt-in only. The normal build, tests and simulator never fetch a remote catalog.
    set(PUCK_IR_ARCHIVE "" CACHE FILEPATH "Use a previously downloaded OpenInfrared ZIP offline")
    set(ir_options)
    if(PUCK_IR_ARCHIVE)
        list(APPEND ir_options --archive "${PUCK_IR_ARCHIVE}")
    endif()
    add_custom_target(ir_catalog
        COMMAND "${Python3_EXECUTABLE}" -B -m desktop.ir.build_ir_menu
                --output "${CMAKE_BINARY_DIR}/ir/menu.json" ${ir_options}
        WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}"
        VERBATIM)
    if(PUCK_BEAMHOUND)
        add_custom_target(ir_picker_data
            COMMAND "${Python3_EXECUTABLE}" -B -m desktop.ir.build_ir_picker
                    --output "${CMAKE_BINARY_DIR}/ir/picker" ${ir_options}
            WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}"
            VERBATIM)
    endif()
endif()
