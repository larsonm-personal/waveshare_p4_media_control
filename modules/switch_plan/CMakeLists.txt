add_library(switch_plan INTERFACE)
target_include_directories(switch_plan INTERFACE "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(switch_plan INTERFACE av_switch_targets)

if(NOT PUCK_CORE_ONLY)
    add_library(switch_config switch_config.cpp switch_output.cpp)
    target_link_libraries(switch_config PUBLIC switch_plan nlohmann_json::nlohmann_json PRIVATE puck_runtime)
endif()
