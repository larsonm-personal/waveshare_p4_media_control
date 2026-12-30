idf_component_register(SRCS "memory.c" PRIV_REQUIRES esp_hw_support esp_system)
include("${CMAKE_CURRENT_LIST_DIR}/../../../../../rust/bridge/cargo.cmake")
puck_link_rust(puck-probes ir-pack)
