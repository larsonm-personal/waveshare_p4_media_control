cmake_minimum_required(VERSION 3.24)
project(sequencer LANGUAGES CXX)

# The room's plan compiler only needs the resolved targets, not the worker.
add_library(av_switch_targets INTERFACE)
target_include_directories(av_switch_targets INTERFACE "${CMAKE_CURRENT_SOURCE_DIR}")
target_compile_features(av_switch_targets INTERFACE cxx_std_17)

add_library(av_sequence STATIC sequence.cpp)
target_link_libraries(av_sequence PUBLIC av_switch_targets)

if(PROJECT_IS_TOP_LEVEL)
    enable_testing()
endif()
option(SEQUENCER_BUILD_TESTS "Build offline sequencing tests" ${PROJECT_IS_TOP_LEVEL})
if(SEQUENCER_BUILD_TESTS)
    add_executable(sequence_tests tests/sequence_test.cpp)
    target_link_libraries(sequence_tests PRIVATE av_sequence)
    add_test(NAME sequence_policy COMMAND sequence_tests)
endif()
