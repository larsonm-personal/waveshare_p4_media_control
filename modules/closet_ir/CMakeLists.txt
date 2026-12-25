cmake_minimum_required(VERSION 3.24)
project(closet_ir LANGUAGES CXX)
if(PROJECT_IS_TOP_LEVEL)
    enable_testing()
    find_package(Python3 3.11 COMPONENTS Interpreter QUIET)
endif()

# Exercise the ESPHome ring on the desktop without linking the board SDK.
add_executable(closet_ir_ring_test tests/ring.cpp)
target_compile_features(closet_ir_ring_test PRIVATE cxx_std_17)
add_test(NAME closet_ir_ring COMMAND closet_ir_ring_test)

# Prefer the module's environment so transmitter checks use its pinned API.
if(WIN32)
    set(ir_python "${CMAKE_CURRENT_SOURCE_DIR}/.venv/Scripts/python.exe")
else()
    set(ir_python "${CMAKE_CURRENT_SOURCE_DIR}/.venv/bin/python")
endif()
if(NOT EXISTS "${ir_python}" AND Python3_Interpreter_FOUND AND Python3_VERSION VERSION_GREATER_EQUAL 3.11)
    set(ir_python "${Python3_EXECUTABLE}")
endif()
if(EXISTS "${ir_python}")
    add_test(NAME closet_ir_client
        COMMAND "${ir_python}" -B -m unittest discover -s tests -p test_client.py
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
endif()
