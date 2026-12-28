set(modules "../../modules")
set(admin "${modules}/local_admin")
set(ha "${modules}/ha_enrollment")
set(secrets "${modules}/device_secret")
set(wifi "${modules}/wifi_settings")
set(entry_files "${ha}/home_assistant_token_entry.template.json" "${wifi}/wifi_password_entry.template.json")
list(APPEND room_libs denon esp_netif esp_event lwip tcp_transport esp_http_client esp_https_server
    esp_wifi esp-tls mbedtls espressif__cjson esp_hw_support espressif__zlib espressif__mdns ha_discovery tinyxml2 fatfs spi_flash)
set(room_includes "${admin}" "${ha}" "${secrets}" "${wifi}" "${modules}/ha_observer" "${modules}/lg_webos" "${modules}/lan" "${modules}/android_tv" "${modules}/cast_status" "${modules}")
list(APPEND extra_sources
    "storage/wheel_store.cpp" "storage/restore.cpp" "usb/volume.cpp" "usb/handsets.cpp"
    "usb/handset_review.cpp" "usb/files.cpp" "${modules}/image_remote/artwork.cpp"
    "${admin}/credentials.cpp" "${modules}/lan/identity.cpp" "room/private_store.cpp" "room/commands.cpp" "room/television.cpp" "room/room.cpp"
    "room/capture.cpp" "${modules}/heos/observer.cpp"
    "room/cast.cpp" "${modules}/cast_status/monitor.cpp"
    "room/assistant.cpp" "room/discovery.cpp" "room/shield.cpp" "room/reports.cpp" "room/remotes.cpp"
    "room/app.cpp" "room/equipment.cpp" "room/web.cpp" "room/settings.cpp" "room/handsets.cpp"
    "${modules}/lan/stream.cpp" "${modules}/android_tv/android_tv.cpp" "${modules}/android_tv/pairing.cpp"
    "${modules}/lan/websocket.cpp" "${modules}/lan/trust.cpp" "${modules}/lg_webos/webos.cpp"
    "${admin}/certificate.cpp"
    "${secrets}/device_secret.cpp" "${secrets}/entry_file.cpp"
    "${ha}/enrollment.cpp" "${ha}/account_files.cpp" "${ha}/switch_links.cpp"
    "${ha}/discovery.cpp" "${ha}/ha_https.cpp" "${modules}/ha_observer/ha_observer.cpp"
    "${wifi}/settings.cpp" "${wifi}/seal.cpp" "${wifi}/entry.cpp"
    "../../adapters/display/admin_theme.cpp"
    "../../adapters/home_assistant/ha_switches.cpp" "../../adapters/home_assistant/ha_esp.cpp")
if(NOT release)
    list(APPEND extra_sources "virtual/network.cpp" "virtual/drive.cpp" "virtual/entropy.cpp")
endif()
