# Linked only for PUCK_OTA_DEMO. All virtual clients and example credentials
# stay together so a board build has no reason to resolve any of these paths.
set(trial "${CMAKE_CURRENT_LIST_DIR}")
list(APPEND extra_sources
    "${trial}/trial.cpp" "${trial}/layouts.cpp" "${trial}/clients/console.cpp" "${trial}/clients/host.cpp"
    "${trial}/clients/drive.cpp" "${trial}/clients/handsets.cpp" "${trial}/clients/usb.cpp" "${trial}/clients/browser.cpp"
    "${trial}/clients/webmin.cpp" "${trial}/faults/files.cpp"
    "${trial}/peripherals/mdns_lan.cpp" "${trial}/peripherals/network.cpp" "${trial}/peripherals/station.cpp"
    "${trial}/peripherals/usb.cpp" "${trial}/peripherals/usb_cable.cpp"
    "${trial}/equipment/room_memory.cpp" "${trial}/equipment/ha_fixture.cpp" "${trial}/equipment/ha_room.cpp")
list(APPEND ota_libs hid_input esp_hal_uart esp_driver_sdmmc sdmmc)
set(certs "$ENV{IDF_PATH}/examples/protocols/https_server/simple/main/certs")
set(test_files "${trial}/peripherals/webmin.test.json" "${certs}/cacert.pem" "${certs}/servercert.pem" "${certs}/prvtkey.pem")
