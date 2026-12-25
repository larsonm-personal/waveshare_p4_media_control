# Exercise the ESPHome ring on the desktop without linking the board SDK.
add_executable(closet_ir_ring_test tests/ring.cpp)
add_test(NAME closet_ir_ring COMMAND closet_ir_ring_test)

if(Python3_Interpreter_FOUND AND Python3_VERSION VERSION_GREATER_EQUAL 3.11)
    add_test(NAME closet_ir_client
        COMMAND "${Python3_EXECUTABLE}" -B -m unittest discover -s tests -p test_client.py
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
endif()
