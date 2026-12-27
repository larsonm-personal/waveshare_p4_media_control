# Both the host library and the ESP-IDF component use the same pages.
set(media_sources media.cpp output_log.cpp)
set(core_sources puck.cpp ui/touch.cpp ui/settings.cpp)
set(face_sources
    face.cpp paint.cpp ui/widgets.cpp
    ui/pages/player_page.cpp
    ui/pages/favorites_page.cpp
    ui/pages/remote_page.cpp
    ui/pages/keypad_page.cpp
    ui/pages/scenes_page.cpp
    ui/pages/settings_page.cpp
    ui/pages/network_page.cpp
    ui/pages/choices_page.cpp
    ui/pages/browser_page.cpp
    ui/pages/denon_page.cpp
    ui/pages/step_page.cpp
    ui/pages/playback_page.cpp
    ui/pages/observer_page.cpp)

# Partial pages and standalone dials use the factory choices too. Keep the
# portable UI free of a runtime JSON dependency.
function(puck_settings_layout target)
    set(page "${CMAKE_CURRENT_SOURCE_DIR}/defaults/pages/settings.json")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${page}")
    file(READ "${page}" settings)
    foreach(field screen_seconds sleep_minutes)
        string(JSON values GET "${settings}" "${field}")
        string(REGEX REPLACE "\\[|\\]" "" ${field} "${values}")
    endforeach()
    configure_file(ui/settings_layout.cpp.in settings_layout.cpp @ONLY)
    target_sources(${target} PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/settings_layout.cpp")
endfunction()

# One build stamp for LVGL and Webmin, refreshed even on incremental builds.
function(puck_build_stamp target)
    set(header "${CMAKE_CURRENT_BINARY_DIR}/puck_build_info.h")
    add_custom_target(puck_build_info
        COMMAND "${CMAKE_COMMAND}" "-DOUTPUT=${header}" -P "${CMAKE_CURRENT_SOURCE_DIR}/build_info.cmake"
        BYPRODUCTS "${header}"
        VERBATIM)
    add_dependencies(${target} puck_build_info)
    target_include_directories(${target} PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
endfunction()

if(COMMAND idf_component_register)
    idf_component_register(SRCS ${media_sources} ${core_sources} ${face_sources} INCLUDE_DIRS "." REQUIRES lvgl)
    target_compile_features(${COMPONENT_LIB} PUBLIC cxx_std_17)
    puck_settings_layout(${COMPONENT_LIB})
    puck_build_stamp(${COMPONENT_LIB})
    return()
endif()

add_library(puck_media STATIC ${media_sources})
target_include_directories(puck_media PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_compile_features(puck_media PUBLIC cxx_std_17)

add_library(puck_core STATIC ${core_sources})
puck_settings_layout(puck_core)
target_link_libraries(puck_core PUBLIC puck_media)

if(TARGET lvgl::lvgl)
    add_library(puck_face STATIC ${face_sources})
    target_link_libraries(puck_face PUBLIC puck_core lvgl::lvgl)
    puck_build_stamp(puck_face)
endif()
