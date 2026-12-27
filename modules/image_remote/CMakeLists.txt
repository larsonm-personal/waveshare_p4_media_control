add_library(image_remote geometry.cpp profile.cpp bindings.cpp)
target_include_directories(image_remote PUBLIC .)
target_compile_features(image_remote PUBLIC cxx_std_17)
target_link_libraries(image_remote PUBLIC nlohmann_json::nlohmann_json)

# The geometry and bindings remain usable without an XML dependency.
if(TARGET tinyxml2::tinyxml2)
    add_library(image_remote_artwork artwork.cpp)
    target_compile_features(image_remote_artwork PRIVATE cxx_std_20)
    target_link_libraries(image_remote_artwork PUBLIC image_remote PRIVATE tinyxml2::tinyxml2)
endif()
