add_executable(admin_theme admin_theme.cpp)
target_link_libraries(admin_theme PRIVATE admin_theme_css page_config)
add_test(NAME webmin_dial_theme COMMAND admin_theme "${PROJECT_SOURCE_DIR}/display.example.json")

add_executable(wheel_files wheel_files.cpp)
target_link_libraries(wheel_files PRIVATE wheel_documents)
add_test(NAME usb_wheel_files COMMAND wheel_files)

include("../../modules/setup_layout/build.cmake")
add_library(maintenance_pages STATIC)
add_setup_layout(maintenance_pages "${Python3_EXECUTABLE}")
target_link_libraries(maintenance_pages PUBLIC nlohmann_json::nlohmann_json puck_runtime)
add_executable(maintenance_layout maintenance.cpp)
target_link_libraries(maintenance_layout PRIVATE maintenance_pages)
add_test(NAME maintenance_projection COMMAND maintenance_layout)

# Inject failures at the private storage boundary without SDK or real flash.
add_executable(wheel_activation ../migration/flash/activation.cpp
    ../../hardware/main/storage/wheel_store.cpp)
target_compile_features(wheel_activation PRIVATE cxx_std_20)
target_include_directories(wheel_activation PRIVATE ../migration/flash ../../hardware/main)
target_link_libraries(wheel_activation PRIVATE wheel_documents maintenance_pages image_remote ha_links)
add_test(NAME wheel_activation COMMAND wheel_activation)

add_executable(wheel_decoder decoder.cpp)
target_link_libraries(wheel_decoder PRIVATE local_document puck_runtime)
add_test(NAME wheel_decoder COMMAND wheel_decoder)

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
