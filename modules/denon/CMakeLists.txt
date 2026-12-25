cmake_minimum_required(VERSION 3.24)
project(denon LANGUAGES CXX)
option(DENON_CONTROLS_ONLY "Build the receiver commands without XML or WinHTTP" OFF)
option(DENON_BUILD_TESTS "Build the Denon tests" ${PROJECT_IS_TOP_LEVEL})
if(PROJECT_IS_TOP_LEVEL)
    enable_testing()
endif()

add_library(denon STATIC controls.cpp)
target_compile_features(denon PUBLIC cxx_std_17)
target_include_directories(denon PUBLIC include)
if(DENON_CONTROLS_ONLY)
    return()
endif()

include(FetchContent)

if(NOT TARGET tinyxml2::tinyxml2)
    set(tinyxml2_BUILD_TESTING OFF)
    FetchContent_Declare(tinyxml2
        URL https://codeload.github.com/leethomason/tinyxml2/tar.gz/refs/tags/11.0.0
        URL_HASH SHA256=5556deb5081fb246ee92afae73efd943c889cef0cafea92b0b82422d6a18f289)
    FetchContent_MakeAvailable(tinyxml2)
endif()

target_sources(denon PRIVATE avr.cpp)
target_link_libraries(denon PRIVATE tinyxml2::tinyxml2)

if(WIN32)
    add_library(denon_windows STATIC windows.cpp)
    target_link_libraries(denon_windows PUBLIC denon PRIVATE winhttp)
    target_compile_definitions(denon_windows PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN)
    add_executable(denon_read example.cpp)
    target_link_libraries(denon_read PRIVATE denon_windows)
    add_executable(denon_set set.cpp)
    target_link_libraries(denon_set PRIVATE denon_windows)
endif()

if(DENON_BUILD_TESTS)
    find_package(Python3 COMPONENTS Interpreter QUIET)
    add_executable(denon_tests tests/test.cpp)
    target_link_libraries(denon_tests PRIVATE denon)
    add_test(NAME denon_protocol COMMAND denon_tests)
    if(WIN32 AND Python3_Interpreter_FOUND)
        add_test(NAME denon_http COMMAND "${Python3_EXECUTABLE}" -B
            "${CMAKE_CURRENT_SOURCE_DIR}/tests/http_test.py" "$<TARGET_FILE:denon_read>" "$<TARGET_FILE:denon_set>")
    endif()
endif()
