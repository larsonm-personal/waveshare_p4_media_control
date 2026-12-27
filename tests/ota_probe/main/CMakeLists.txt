# Only public test certificates from the installed SDK. This image runs in ESP-EMU.
set(certs "$ENV{IDF_PATH}/examples/protocols/https_server/simple/main/certs")
idf_component_register(SRCS "probe.cpp" "loopback.cpp"
    PRIV_REQUIRES esp_partition app_update bootloader_support esp_system
                  esp_https_server esp_http_client esp_netif esp_event lwip
    EMBED_TXTFILES "${certs}/cacert.pem" "${certs}/servercert.pem" "${certs}/prvtkey.pem")
