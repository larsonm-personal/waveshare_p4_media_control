# Native tools resolve entity names without the board's credential store or network stack.
add_library(ha_links switch_links.cpp)
target_include_directories(ha_links PUBLIC .)
target_link_libraries(ha_links PUBLIC switch_plan nlohmann_json::nlohmann_json)
