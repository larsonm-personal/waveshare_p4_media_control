include("${CMAKE_CURRENT_LIST_DIR}/../../../third_party/cmake/json_idf.cmake")
set(remote "${CMAKE_CURRENT_LIST_DIR}/../../../modules/image_remote")
idf_component_register(SRCS "remote_store.cpp" "records.cpp" "${remote}/bindings.cpp" "${remote}/geometry.cpp" "${remote}/profile.cpp"
    INCLUDE_DIRS "." "${remote}"
    REQUIRES lvgl__lvgl
    PRIV_REQUIRES esp_partition heap esp_timer mbedtls)
target_include_directories(${COMPONENT_LIB} SYSTEM PRIVATE "${PUCK_JSON_INCLUDE}")
target_compile_options(${COMPONENT_LIB} PRIVATE -Os)
