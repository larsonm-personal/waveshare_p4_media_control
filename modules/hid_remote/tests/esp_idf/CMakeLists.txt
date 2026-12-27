cmake_minimum_required(VERSION 3.24)
set(PROJECT_VER "1")
set(EXTRA_COMPONENT_DIRS "${CMAKE_CURRENT_LIST_DIR}/../.."
                         "${CMAKE_CURRENT_LIST_DIR}/../../hid_input"
                         "${CMAKE_CURRENT_LIST_DIR}/../../hid_player")
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
idf_build_set_property(MINIMAL_BUILD ON)
project(hid_check)
