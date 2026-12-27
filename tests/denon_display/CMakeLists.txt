cmake_minimum_required(VERSION 3.24)
set(PROJECT_VER "1")
set(root "${CMAKE_CURRENT_LIST_DIR}/../..")
set(EXTRA_COMPONENT_DIRS "${root}/src" "${root}/modules/denon" "${root}/third_party/esp_idf/tinyxml2")
if(PUCK_LVGL_DIR)
    list(APPEND EXTRA_COMPONENT_DIRS "${PUCK_LVGL_DIR}")
endif()
set(SDKCONFIG_DEFAULTS
    "${root}/modules/denon/tests/esp_idf/sdkconfig.defaults"
    "${root}/src/tests/esp_idf/sdkconfig.defaults"
    "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.defaults")
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
idf_build_set_property(MINIMAL_BUILD ON)
project(denon_display)
