cmake_minimum_required(VERSION 3.24)
project(puck LANGUAGES C CXX)
set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
option(PUCK_CORE_ONLY "Build portable logic and tests without the desktop dependencies" OFF)
option(PUCK_PLAN_ONLY "Build the offline console tools and portable tests with JSON only" OFF)
enable_testing()
set(VOLUME_BUILD_TESTS ON)
add_subdirectory(modules/ui_volume)
set(DENON_BUILD_TESTS ON)
set(SEQUENCER_BUILD_TESTS ON)
add_subdirectory(modules/sequencer)
add_library(puck_core src/puck.cpp)
target_include_directories(puck_core PUBLIC src)
add_executable(core_tests tests/core.cpp)
target_link_libraries(core_tests PRIVATE puck_core)
add_test(NAME puck_core_logic COMMAND core_tests)

if(PUCK_CORE_ONLY)
    set(DENON_CONTROLS_ONLY ON)
    add_subdirectory(modules/denon)
    return()
endif()

include(FetchContent)

if(PUCK_PLAN_ONLY)
    set(DENON_CONTROLS_ONLY ON)
else()
    set(CONFIG_LV_BUILD_DEMOS OFF CACHE BOOL "")
    set(CONFIG_LV_BUILD_EXAMPLES OFF CACHE BOOL "")
    set(CONFIG_LV_USE_THORVG_INTERNAL OFF CACHE BOOL "")
    set(LV_BUILD_CONF_PATH "${CMAKE_CURRENT_SOURCE_DIR}/desktop/lv_conf.h" CACHE FILEPATH "")
    FetchContent_Declare(lvgl
        URL https://codeload.github.com/lvgl/lvgl/tar.gz/refs/tags/v9.5.0
        URL_HASH SHA256=34a955cdf3a2d005507b704e87357af669a114523b6d3f77b5344fdc68717bc6)
    FetchContent_MakeAvailable(lvgl)
    if(MSVC)
        target_compile_options(lvgl PRIVATE /MP /utf-8)
    endif()
endif()

FetchContent_Declare(json
    URL https://codeload.github.com/nlohmann/json/tar.gz/refs/tags/v3.12.0
    URL_HASH SHA256=4b92eb0c06d10683f7447ce9406cb97cd4b453be18d7279320f7b2f025c10187)
FetchContent_MakeAvailable(json)

if(MSVC)
    add_compile_options(/W4 /utf-8)
endif()

find_package(Python3 COMPONENTS Interpreter QUIET)
add_subdirectory(modules/denon)

add_library(scene_config desktop/config.cpp)
target_include_directories(scene_config PUBLIC desktop)
target_link_libraries(scene_config PUBLIC puck_core nlohmann_json::nlohmann_json denon av_sequence)
add_executable(puck_config desktop/config_tool.cpp)
target_link_libraries(puck_config PRIVATE scene_config)

# The console and dial share a room with no live transports.
add_library(simulated_room desktop/room.cpp desktop/mock_equipment.cpp)
target_link_libraries(simulated_room PUBLIC scene_config)
add_executable(puck_plan desktop/plan.cpp)
target_link_libraries(puck_plan PRIVATE simulated_room)
if(Python3_Interpreter_FOUND)
    add_test(NAME scene_settings COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/tests/settings.py" "$<TARGET_FILE:puck_config>"
        "$<TARGET_FILE:puck_plan>" "${CMAKE_CURRENT_SOURCE_DIR}/config.example.json")
    add_test(NAME scene_preview COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/tests/plan.py" "$<TARGET_FILE:puck_plan>"
        "${CMAKE_CURRENT_SOURCE_DIR}/config.example.json")
endif()

if(PUCK_PLAN_ONLY)
    return()
endif()

set(HA_OBSERVER_TESTS ON)
add_subdirectory(modules/ha_observer)
add_library(puck_face src/face.cpp)
target_link_libraries(puck_face PUBLIC puck_core lvgl::lvgl)
add_library(simulator desktop/panel.cpp desktop/display.cpp desktop/observe.cpp desktop/ha_config.cpp
    desktop/denon_view.cpp
    desktop/denon_demo.cpp)
target_include_directories(simulator PUBLIC desktop)
target_link_libraries(simulator PUBLIC simulated_room puck_face ha_observer volume_dial)

if(WIN32)
    target_sources(simulator PRIVATE desktop/home_assistant.cpp)
    target_compile_definitions(simulator PRIVATE UNICODE _UNICODE WIN32_LEAN_AND_MEAN NOMINMAX)
    target_link_libraries(simulator PRIVATE winhttp)
    add_executable(puck WIN32 desktop/main.cpp)
    target_compile_definitions(puck PRIVATE UNICODE _UNICODE WIN32_LEAN_AND_MEAN NOMINMAX)
    target_link_libraries(puck PRIVATE simulator denon_windows)
endif()

add_executable(puck_tests tests/test.cpp)
target_link_libraries(puck_tests PRIVATE simulator)
target_compile_definitions(puck_tests PRIVATE PUCK_CAPTURE_DIR="${CMAKE_CURRENT_BINARY_DIR}")
add_test(NAME puck_tests COMMAND puck_tests WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")

add_subdirectory(modules/closet_ir)
add_subdirectory(modules/lg_webos)
add_subdirectory(modules/android_tv)
add_subdirectory(modules/cast_status)

if(WIN32 AND Python3_Interpreter_FOUND)
    add_test(NAME local_ha COMMAND "${Python3_EXECUTABLE}"
        "${CMAKE_CURRENT_SOURCE_DIR}/tests/mock_ha.py" "$<TARGET_FILE:puck_tests>")
endif()
