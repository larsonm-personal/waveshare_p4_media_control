# Build the same dial for the native comparison tool and the P4 live transport.
set(live_room_sources
    "${CMAKE_CURRENT_LIST_DIR}/receiver_query.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/routing.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/direct_control.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/dial.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/handset.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/remote_panel.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/pairing_menu.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/readings.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/scene_control.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/scene_report.cpp"
    "${CMAKE_CURRENT_LIST_DIR}/volume_control.cpp")
