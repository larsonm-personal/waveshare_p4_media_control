cmake_minimum_required(VERSION 3.24)
set(PROJECT_VER "1")
set(EXTRA_COMPONENT_DIRS "${CMAKE_CURRENT_LIST_DIR}/../.."
                         "${CMAKE_CURRENT_LIST_DIR}/../../../modules/room_sim"
                         "${CMAKE_CURRENT_LIST_DIR}/../../../modules/ui_volume")
if(PUCK_LVGL_DIR)
    list(APPEND EXTRA_COMPONENT_DIRS "${PUCK_LVGL_DIR}")
endif()
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
idf_build_set_property(MINIMAL_BUILD ON)
project(dial_check)
