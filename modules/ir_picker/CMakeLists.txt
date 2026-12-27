include("${CMAKE_CURRENT_LIST_DIR}/../../third_party/cmake/beamhound.cmake")

add_library(ir_picker STATIC picker.cpp button_filter.cpp example.cpp)
target_include_directories(ir_picker PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
target_link_libraries(ir_picker PUBLIC beamhound_core)

# The upstream desktop tool also copies all profiles. This reader needs only
# the compact index. Generating it is a separate, opt-in build step.
add_executable(puck_ir_index make_index.cpp)
target_link_libraries(puck_ir_index PRIVATE beamhound_core)

option(PUCK_FLIPPER_DATA "Fetch Flipper Devices IRDB for the optional ir_flipper_data target" OFF)
if(PUCK_FLIPPER_DATA)
    include("${CMAKE_CURRENT_LIST_DIR}/../../third_party/cmake/flipper_irdb.cmake")
    add_custom_target(ir_flipper_data
        COMMAND puck_ir_index "${flipper_irdb_SOURCE_DIR}/database/categories" "${ir_dir}/flipper.bin"
        VERBATIM)
endif()

if(IR_PICKER_TESTS)
    add_executable(ir_picker_tests tests/picker_test.cpp)
    target_link_libraries(ir_picker_tests PRIVATE ir_picker)
    add_test(NAME ir_picker COMMAND ir_picker_tests)
endif()
