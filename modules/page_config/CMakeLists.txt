add_library(page_config page_config.cpp action_json.cpp regions_json.cpp content_json.cpp shortcut_json.cpp equipment_json.cpp ir_button.cpp theme_config.cpp)
target_include_directories(page_config PUBLIC . PRIVATE ../image_remote)
target_link_libraries(page_config PUBLIC puck_core denon nlohmann_json::nlohmann_json PRIVATE puck_runtime)
