set(bridge "${CMAKE_CURRENT_LIST_DIR}/../../../../../rust/bridge")
idf_component_register(SRCS "${bridge}/http.c"
    PRIV_REQUIRES esp_netif esp_event esp_http_client lwip esp_timer mbedtls)
include("${bridge}/cargo.cmake")
puck_link_rust(puck-probes receiver disc)
puck_sdk_headers(http)
