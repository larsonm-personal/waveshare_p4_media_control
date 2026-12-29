idf_component_register(SRCS "identity.cpp" "stream.cpp" "trust.cpp" "websocket.cpp"
    INCLUDE_DIRS "." REQUIRES tcp_transport mbedtls PRIV_REQUIRES lwip)
target_compile_features(${COMPONENT_LIB} PUBLIC cxx_std_20)
target_compile_options(${COMPONENT_LIB} PRIVATE -Os)
