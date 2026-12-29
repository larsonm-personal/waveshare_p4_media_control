cmake_minimum_required(VERSION 3.24)
project(FaceExample LANGUAGES C CXX)
enable_testing()

# Reuse only LVGL, its generated headers and the configuration it was built with.
add_library(lvgl::lvgl STATIC IMPORTED)
set_property(TARGET lvgl::lvgl PROPERTY IMPORTED_LOCATION "${EXTERNAL_LIBRARY}")
target_include_directories(lvgl::lvgl INTERFACE "${EXTERNAL_LVGL}" "${EXTERNAL_GENERATED}" "${CMAKE_CURRENT_SOURCE_DIR}")
target_compile_definitions(lvgl::lvgl INTERFACE LV_KCONFIG_IGNORE LV_LVGL_H_INCLUDE_SIMPLE
    "LV_CONF_PATH=\"${CMAKE_CURRENT_SOURCE_DIR}/lv_conf.h\"")
add_subdirectory(src)
if(TARGET denon OR TARGET live_room OR TARGET room_sim)
    message(FATAL_ERROR "Independent dial pulled an equipment adapter")
endif()
add_executable(example src/tests/press_release.cpp)
target_link_libraries(example PRIVATE puck_face)
add_test(NAME face_standalone COMMAND example)
