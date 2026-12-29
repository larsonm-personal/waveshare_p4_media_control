# Both the host library and the ESP-IDF component use the same pages.
set(media_sources media.cpp output_log.cpp)
set(core_sources puck.cpp ui/touch.cpp ui/settings.cpp)
set(face_sources face.cpp paint.cpp ui/presenter.cpp ui/picture.cpp ui/touch_surface.cpp)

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
    idf_build_get_property(live PUCK_LIVE_ROOM)
    idf_build_get_property(python PYTHON)
    include("../rust/controller.cmake")
    set(profile riscv32imafc-unknown-none-elf)
    if(NOT live)
        set(profile "display-${profile}")
    endif()
    puck_link_controller(${COMPONENT_LIB} "${python}" "${profile}")
    return()
endif()

add_library(puck_media STATIC ${media_sources})
target_include_directories(puck_media PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_compile_features(puck_media PUBLIC cxx_std_17)

add_library(puck_core STATIC ${core_sources})
puck_settings_layout(puck_core)
target_link_libraries(puck_core PUBLIC puck_media)

# JSON tools also use the document service. One controller archive per
# executable, shared by the document reader and the device if present.
if(TARGET lvgl::lvgl OR PUCK_DEVICE_HOST)
    add_library(puck_runtime INTERFACE)
    find_package(Python3 3.11 COMPONENTS Interpreter REQUIRED)
    include("../rust/controller.cmake")
    if(PUCK_DEVICE_HOST AND NOT PUCK_PLAN_ONLY AND NOT PUCK_CORE_ONLY)
        puck_link_controller(puck_runtime "${Python3_EXECUTABLE}" host)
        # Put the one reverse hook after the Rust archive for static linkers.
        add_library(puck_receiver_hook STATIC "../modules/live_room/receiver_query.cpp")
        add_dependencies(puck_receiver_hook puck_controller)
        target_include_directories(puck_receiver_hook PRIVATE
            "$<TARGET_PROPERTY:puck_runtime,INTERFACE_INCLUDE_DIRECTORIES>")
        target_link_libraries(puck_receiver_hook PRIVATE denon)
        target_link_libraries(puck_runtime INTERFACE puck_receiver_hook)
    else()
        puck_link_controller(puck_runtime "${Python3_EXECUTABLE}" display-host)
    endif()
endif()

if(TARGET lvgl::lvgl)
    add_library(puck_face STATIC ${face_sources})
    target_link_libraries(puck_face PUBLIC puck_core lvgl::lvgl puck_runtime)
    puck_build_stamp(puck_face)
endif()
