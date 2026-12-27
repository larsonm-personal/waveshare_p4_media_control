idf_component_register(
    SRCS "main.cpp" "../monitor.cpp" "../receiver.cpp" "../../../src/tests/surface.cpp"
         "../../../adapters/denon/denon_face.cpp" "../../../adapters/denon/denon_poll.cpp" "../../../adapters/denon/denon_dial.cpp"
         "../../../adapters/denon/player_report.cpp"
    INCLUDE_DIRS ".." "../../../src/tests" "../../../adapters" "../../../modules/denon/tests"
    PRIV_REQUIRES src denon esp_psram esp_http_server esp_netif esp_event)
# The loopback header lives outside the project path stripped by ESP-IDF.
get_filename_component(receiver_tests "../../../modules/denon/tests" ABSOLUTE)
target_compile_options(${COMPONENT_LIB} PRIVATE "-fmacro-prefix-map=${receiver_tests}=denon/tests")
