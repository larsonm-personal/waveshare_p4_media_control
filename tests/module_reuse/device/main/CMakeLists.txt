set(bridge "${CMAKE_CURRENT_LIST_DIR}/../rust/bridge")
idf_component_register(SRCS "${bridge}/identity.c"
    PRIV_REQUIRES mbedtls tcp_transport esp-tls lwip esp_timer)
include("${bridge}/cargo.cmake")
puck_link_rust(kiosk default)
puck_sdk_headers(players)
