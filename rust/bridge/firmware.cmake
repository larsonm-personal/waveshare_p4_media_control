include("${CMAKE_CURRENT_LIST_DIR}/cargo.cmake")
idf_component_get_property(lvgl_dir lvgl__lvgl COMPONENT_DIR)
puck_link_rust(puck-product ${features})
puck_sdk_headers(product)
