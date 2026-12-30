set(bridge "${CMAKE_CURRENT_LIST_DIR}/../../../rust/bridge")
idf_component_register(
    SRCS "${bridge}/graphics.c" "${bridge}/heap.c" "${bridge}/task.c" "${bridge}/http.c"
    PRIV_REQUIRES esp_timer esp_psram esp_hw_support lvgl__lvgl
                  mbedtls esp_http_client esp_event esp_netif lwip)
target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_RAM_TEST)
include("${bridge}/cargo.cmake")
puck_link_rust(puck-product ram-receiver)
puck_sdk_headers(product)
