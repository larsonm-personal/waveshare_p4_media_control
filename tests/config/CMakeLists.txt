if(Python3_Interpreter_FOUND)
    add_test(NAME switch_preview COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/switch_preview.py" "${bin}/puck_config${exe}" "${switch_example}")
    add_test(NAME switch_settings COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/switch_settings.py" "${bin}/puck_config${exe}" "${switch_example}")
    add_test(NAME switch_links COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/switch_links.py" "${bin}/puck_config${exe}" "${switch_example}")
    add_test(NAME scene_settings COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/settings.py" "${bin}/puck_config${exe}"
        "${bin}/puck_plan${exe}" "${example}")
    add_test(NAME scene_properties COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/scene_properties.py" "${bin}/puck_config${exe}"
        "${bin}/puck_plan${exe}")
    add_test(NAME scene_rules COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/scene_rules.py" "${bin}/puck_config${exe}"
        "${bin}/puck_plan${exe}")
    add_test(NAME scene_preview COMMAND "${Python3_EXECUTABLE}" -B
        "${CMAKE_CURRENT_SOURCE_DIR}/plan.py" "${bin}/puck_plan${exe}"
        "${example}")
endif()
