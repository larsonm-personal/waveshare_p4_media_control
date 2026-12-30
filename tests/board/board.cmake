# Only the signed simulator can see the virtual SD host or example certificates.
list(APPEND sources "${CMAKE_CURRENT_LIST_DIR}/peripherals.c" "${CMAKE_CURRENT_LIST_DIR}/browser.c" "${CMAKE_CURRENT_LIST_DIR}/mdns.c")
list(APPEND drivers esp_hal_uart esp_driver_sdmmc sdmmc)
set(certs "$ENV{IDF_PATH}/examples/protocols/https_server/simple/main/certs")
set(test_files "${certs}/cacert.pem" "${certs}/servercert.pem" "${certs}/prvtkey.pem")
