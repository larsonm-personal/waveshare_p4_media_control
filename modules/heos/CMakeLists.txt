idf_component_register(SRCS "observer.cpp"
    INCLUDE_DIRS "." REQUIRES tcp_transport)
target_compile_features(${COMPONENT_LIB} PUBLIC cxx_std_20)
target_compile_options(${COMPONENT_LIB} PRIVATE -Os)

idf_build_get_property(json_include NLOHMANN_JSON_INCLUDE)
if(NOT EXISTS "${json_include}/nlohmann/json.hpp")
    message(FATAL_ERROR "Set the NLOHMANN_JSON_INCLUDE build property to your nlohmann/json header directory.")
endif()
target_include_directories(${COMPONENT_LIB} SYSTEM PUBLIC "${json_include}")
