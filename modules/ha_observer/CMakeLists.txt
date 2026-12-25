cmake_minimum_required(VERSION 3.24)
project(ha_observer LANGUAGES CXX)

if(NOT TARGET nlohmann_json::nlohmann_json)
    include(FetchContent)
    FetchContent_Declare(json
        URL https://codeload.github.com/nlohmann/json/tar.gz/refs/tags/v3.12.0
        URL_HASH SHA256=4b92eb0c06d10683f7447ce9406cb97cd4b453be18d7279320f7b2f025c10187)
    FetchContent_MakeAvailable(json)
endif()

add_library(ha_observer STATIC ha_observer.cpp)
target_compile_features(ha_observer PUBLIC cxx_std_17)
target_include_directories(ha_observer PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(ha_observer PRIVATE nlohmann_json::nlohmann_json)

if(PROJECT_IS_TOP_LEVEL)
    enable_testing()
endif()
option(HA_OBSERVER_TESTS "Test entity decoding and polling" ${PROJECT_IS_TOP_LEVEL})
if(HA_OBSERVER_TESTS)
    add_executable(ha_observer_test test.cpp)
    target_link_libraries(ha_observer_test PRIVATE ha_observer)
    add_test(NAME ha_observer_policy COMMAND ha_observer_test)
endif()
