idf_component_register(SRCS "android_tv.cpp" "pairing.cpp"
    INCLUDE_DIRS "." REQUIRES lan PRIV_REQUIRES esp_timer mbedtls)
target_compile_features(${COMPONENT_LIB} PUBLIC cxx_std_20)
target_compile_options(${COMPONENT_LIB} PRIVATE -Os)
