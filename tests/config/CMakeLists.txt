add_executable(admin_theme admin_theme.cpp)
target_link_libraries(admin_theme PRIVATE admin_theme_css page_config)
add_test(NAME webmin_dial_theme COMMAND admin_theme "${PROJECT_SOURCE_DIR}/display.example.json")

add_executable(wheel_files wheel_files.cpp)
target_link_libraries(wheel_files PRIVATE wheel_documents)
add_test(NAME usb_wheel_files COMMAND wheel_files)

set(switch_header "${CMAKE_CURRENT_BINARY_DIR}/$<CONFIG>/switch_defaults.h")
add_custom_command(OUTPUT "${switch_header}"
    COMMAND "${CMAKE_COMMAND}" "-Dtool=$<TARGET_FILE:puck_config>" "-Dexample=${switch_example}"
        "-Doutput=${switch_header}" -P "${CMAKE_CURRENT_SOURCE_DIR}/compile_switches.cmake"
    DEPENDS puck_config "${switch_example}" compile_switches.cmake
    VERBATIM)
add_executable(switch_defaults switch_defaults.cpp "${switch_header}")
target_include_directories(switch_defaults PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/$<CONFIG>")
target_link_libraries(switch_defaults PRIVATE switch_plan)
add_test(NAME switch_defaults COMMAND switch_defaults)

if(Python3_Interpreter_FOUND)
    add_test(NAME switch_preview COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/switch_preview.py" "$<TARGET_FILE:puck_config>" "${switch_example}")
    add_test(NAME switch_settings COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/switch_settings.py" "$<TARGET_FILE:puck_config>" "${switch_example}")
    add_test(NAME switch_links COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/switch_links.py" "$<TARGET_FILE:puck_config>" "${switch_example}")
    add_test(NAME scene_settings COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/settings.py" "$<TARGET_FILE:puck_config>"
        "$<TARGET_FILE:puck_plan>" "${example}")
    add_test(NAME scene_properties COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/scene_properties.py" "$<TARGET_FILE:puck_config>"
        "$<TARGET_FILE:puck_plan>")
    add_test(NAME scene_rules COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/scene_rules.py" "$<TARGET_FILE:puck_config>"
        "$<TARGET_FILE:puck_plan>")
    add_test(NAME scene_preview COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/plan.py" "$<TARGET_FILE:puck_plan>"
        "${example}")
endif()
