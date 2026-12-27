idf_component_register(SRCS "main.cpp" "links.cpp" "offline.c" PRIV_REQUIRES hid_input hid_player esp_hid bt WHOLE_ARCHIVE)

# Test image only. Exercise the real device listener with two synthetic links.
target_link_options(${COMPONENT_LIB} INTERFACE
    "-Wl,--wrap=ble_gap_event_listener_register"
    "-Wl,--wrap=ble_gap_conn_find"
    "-Wl,--wrap=ble_gatts_notify_custom")
