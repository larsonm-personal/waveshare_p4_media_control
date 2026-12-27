if(ESP_PLATFORM)
    idf_component_register(SRCS "hid_dial.cpp" "hid_pairing.cpp" "shield_navigation.cpp"
        INCLUDE_DIRS "." REQUIRES room_sim hid_input)
else()
    add_library(hid_sim hid_dial.cpp hid_pairing.cpp shield_navigation.cpp)
    target_include_directories(hid_sim PUBLIC .)
    target_link_libraries(hid_sim PUBLIC factory_dial hid_input)
endif()
