add_library(image_remote geometry.cpp profile.cpp bindings.cpp)
target_include_directories(image_remote PUBLIC .)
target_compile_features(image_remote PUBLIC cxx_std_17)
target_link_libraries(image_remote PUBLIC nlohmann_json::nlohmann_json)
