idf_component_register(SRCS "install.cpp" "review.cpp" "usb_upload.cpp" INCLUDE_DIRS "."
    PRIV_REQUIRES espressif__cjson app_update esp_app_format bootloader_support esp_partition esp_hw_support mbedtls)
