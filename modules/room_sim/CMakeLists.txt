# The scene controller and equipment goals have no display or simulated transport.
set(worker_sources scenes/scene_run.cpp scenes/scene_planner.cpp scenes/codec_rule.cpp)
set(manual_sources home/equipment_actions.cpp
    home/accessory_buttons.cpp home/lighting_buttons.cpp)
set(panel_sources keyboard/shortcut_menu.cpp home/buttons.cpp home/compression_picker.cpp)
set(room_views home/home_view.cpp home/home_volume.cpp scenes/scene_editor.cpp
    switches/switch_menu.cpp switches/outlet_picker.cpp)
set(demo_sources dial_actions.cpp mock_equipment.cpp)
set(draft_source scenes/scene_draft.cpp)

if(NOT COMMAND idf_component_register)
    add_library(room_workers ${worker_sources} ${manual_sources} scenes/scene_preview.cpp)
    target_include_directories(room_workers PUBLIC . ../page_config)
    target_link_libraries(room_workers PUBLIC puck_media denon av_sequence switch_plan puck_runtime)
    if(PUCK_CORE_ONLY)
        return()
    endif()

    # The settings compiler needs drafts without the equipment and dial.
    add_library(scene_draft ${draft_source})
    target_include_directories(scene_draft PUBLIC .)
    target_link_libraries(scene_draft PUBLIC puck_media denon switch_plan)

    add_library(simulated_equipment mock_equipment.cpp)
    target_link_libraries(simulated_equipment PUBLIC room_workers)
    if(PUCK_PLAN_ONLY)
        return()
    endif()

    add_library(room_panel ${panel_sources} home/sim_buttons.cpp ${room_views})
    target_link_libraries(room_panel PUBLIC room_workers puck_core scene_draft PRIVATE puck_runtime)

    add_library(room_sim dial_actions.cpp)
    target_link_libraries(room_sim PUBLIC room_panel simulated_equipment)
    return()
endif()

idf_build_get_property(live PUCK_LIVE_ROOM)
idf_build_get_property(release PUCK_BOARD_RELEASE)
idf_build_get_property(loopback PUCK_DENON_LOOPBACK)
idf_build_get_property(step PUCK_DENON_STEP_DEMO)
# Only the room, HID and update demos use simulated room equipment.
if(NOT (live OR release OR loopback OR step))
    # The C++ single-outlet worker belongs to the simulated manual controls.
    # Both live profiles use only the shared target types and Rust planner.
    set(demo demo_dial.cpp ${manual_sources} home/sim_buttons.cpp ${demo_sources} ${room_views}
             ../sequencer/sequence.cpp)
endif()
idf_component_register(
    SRCS ${worker_sources} ${panel_sources} ${demo} ${draft_source}
    INCLUDE_DIRS "." ../page_config ../sequencer ../switch_plan ../denon/include
    REQUIRES src)

# A reader build already gets the command definitions from the Denon component.
# Keep the offline room independent of its HTTP and XML dependencies.
idf_build_get_property(components BUILD_COMPONENTS)
if("denon" IN_LIST components)
    idf_component_optional_requires(PRIVATE denon)
else()
    target_sources(${COMPONENT_LIB} PRIVATE ../denon/src/controls.cpp)
endif()

if(live)
    return()
endif()

set(root "${CMAKE_CURRENT_LIST_DIR}/../..")
find_program(PUCK_CONFIG_TOOL NAMES puck_config
    PATHS "${root}/build/Release" "${root}/build" "${root}/build/plan-only/Release" "${root}/build/plan-only"
    NO_DEFAULT_PATH NO_CMAKE_FIND_ROOT_PATH)
if(NOT PUCK_CONFIG_TOOL)
    message(FATAL_ERROR "Build the native puck_config target first or set PUCK_CONFIG_TOOL. See src/tests/esp_idf/README.md.")
endif()
include("dial_defaults.cmake")
add_dial_defaults(${COMPONENT_LIB} "${PUCK_CONFIG_TOOL}")
