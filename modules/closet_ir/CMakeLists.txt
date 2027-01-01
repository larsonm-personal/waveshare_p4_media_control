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

include("${CMAKE_CURRENT_LIST_DIR}/../../third_party/cmake/python.cmake")
puck_python(ir_python "${CMAKE_CURRENT_SOURCE_DIR}")
if(NOT EXISTS "${ir_python}" AND Python3_Interpreter_FOUND AND Python3_VERSION VERSION_GREATER_EQUAL 3.11)
    set(ir_python "${Python3_EXECUTABLE}")
endif()
if(EXISTS "${ir_python}")
    foreach(suite IN ITEMS pack catalog review match trial evidence client ha_emitter)
        add_test(NAME closet_ir_${suite}
            COMMAND "${ir_python}" -B -m unittest discover -s "${CMAKE_CURRENT_SOURCE_DIR}/tests" -p "test_${suite}.py"
            WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}/../..")
    endforeach()
endif()
