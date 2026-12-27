# The scene controller and equipment goals have no display or simulated transport.
set(worker_sources scenes/scene_run.cpp scenes/codec_rule.cpp scenes/scene_preview.cpp home/equipment_actions.cpp
    home/accessory_buttons.cpp home/lighting_buttons.cpp)
set(panel_sources keyboard/shortcut_menu.cpp home/buttons.cpp home/compression_picker.cpp)
set(room_views home/home_view.cpp home/home_volume.cpp scenes/scene_editor.cpp
    switches/switch_menu.cpp switches/outlet_picker.cpp)
set(demo_sources dial_actions.cpp mock_equipment.cpp)
set(draft_source scenes/scene_draft.cpp)

if(NOT COMMAND idf_component_register)
    add_library(room_workers ${worker_sources})
    target_include_directories(room_workers PUBLIC . ../page_config)
    target_link_libraries(room_workers PUBLIC puck_media denon av_sequence switch_plan)
    if(PUCK_CORE_ONLY)
        return()
    endif()

    # The settings compiler needs drafts without the equipment and dial.
    add_library(scene_draft ${draft_source})
    target_include_directories(scene_draft PUBLIC .)
    target_link_libraries(scene_draft PUBLIC puck_media denon av_sequence switch_plan)

    add_library(room_panel ${panel_sources} ${room_views})
    target_link_libraries(room_panel PUBLIC room_workers puck_core volume_dial scene_draft)

    add_library(room_sim ${demo_sources})
    target_link_libraries(room_sim PUBLIC room_panel)
    return()
endif()

idf_build_get_property(live PUCK_LIVE_ROOM)
idf_build_get_property(release PUCK_BOARD_RELEASE)
idf_build_get_property(loopback PUCK_DENON_LOOPBACK)
idf_build_get_property(step PUCK_DENON_STEP_DEMO)
# Only the room, HID and update demos use simulated room equipment.
if(NOT (live OR release OR loopback OR step))
    set(demo demo_dial.cpp ${demo_sources} ${room_views})
endif()
idf_component_register(
    SRCS ${worker_sources} ${panel_sources} ${demo} ${draft_source} ../sequencer/sequence.cpp
    INCLUDE_DIRS "." ../page_config ../sequencer ../switch_plan ../denon/include
    REQUIRES src ui_volume)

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
