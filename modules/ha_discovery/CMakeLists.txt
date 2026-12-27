idf_component_register(SRCS "ha_discovery.cpp" INCLUDE_DIRS "."
    PRIV_REQUIRES espressif__mdns esp_netif)
target_compile_options(${COMPONENT_LIB} PRIVATE -Os)
