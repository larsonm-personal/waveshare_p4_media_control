cmake_minimum_required(VERSION 3.24)
project(puck_graphics LANGUAGES C CXX)
find_package(Python3 REQUIRED COMPONENTS Interpreter)
include(../../third_party/cmake/lvgl.cmake)
set(rust_headers ../app/panel/src/lvgl/sdk.rs)
set(picture ../app/policy/src/picture.rs)
add_custom_command(OUTPUT media_sdk.h media_fonts.inc
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/generate.py" "${CMAKE_CURRENT_BINARY_DIR}" --scope panel
    DEPENDS generate.py ${rust_headers} ${picture}
    VERBATIM)
add_library(puck_graphics STATIC graphics.c media_sdk.h media_fonts.inc)
set_target_properties(puck_graphics PROPERTIES C_STANDARD 11 C_STANDARD_REQUIRED YES)
target_include_directories(puck_graphics PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
target_link_libraries(puck_graphics PRIVATE lvgl)
install(FILES "$<TARGET_FILE:puck_graphics>" "$<TARGET_FILE:lvgl>" DESTINATION lib COMPONENT Puck)
