set(bridge "${CMAKE_CURRENT_LIST_DIR}/../../../../../rust/bridge")
idf_component_register(SRCS "offline.c" "adapter.c" PRIV_REQUIRES esp_hid bt WHOLE_ARCHIVE)
include("${bridge}/cargo.cmake")
puck_link_rust(puck-probes hid)
puck_sdk_headers(hid)

# Test image only. Exercise the real device listener with two synthetic links.
target_link_options(${COMPONENT_LIB} INTERFACE
    "-Wl,--wrap=ble_gap_event_listener_register"
    "-Wl,--wrap=ble_gap_conn_find"
    "-Wl,--wrap=ble_gatts_notify_custom")
