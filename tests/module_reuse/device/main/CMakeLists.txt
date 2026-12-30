set(bridge "${CMAKE_CURRENT_LIST_DIR}/../rust/bridge")
idf_component_register(SRCS "${bridge}/identity.c" "${bridge}/http.c"
    PRIV_REQUIRES mbedtls esp_http_client tcp_transport esp-tls lwip esp_timer)
include("${bridge}/cargo.cmake")
puck_link_rust(kiosk default)
puck_sdk_headers(clients)
