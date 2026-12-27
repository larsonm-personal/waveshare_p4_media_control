# Parse the public wheel and embed the defaults without a host filesystem.
include(factory.cmake)
add_library(room_config scene_config.cpp scene_properties.cpp legacy_scenes.cpp "${CMAKE_CURRENT_BINARY_DIR}/factory.cpp")
target_include_directories(room_config PUBLIC .)
target_link_libraries(room_config PUBLIC page_config switch_config scene_draft PRIVATE image_remote)
