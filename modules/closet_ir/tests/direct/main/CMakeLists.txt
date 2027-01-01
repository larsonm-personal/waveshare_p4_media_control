idf_component_register(PRIV_REQUIRES esp_netif esp_event lwip vfs esp_timer)
include("${CMAKE_CURRENT_LIST_DIR}/../../../../../rust/bridge/cargo.cmake")
puck_link_rust_in("${CMAKE_CURRENT_LIST_DIR}/.." ir-direct-check "${IR_CHECK}")
