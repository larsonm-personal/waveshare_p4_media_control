add_library(admin_theme_css display/admin_theme.cpp)
target_include_directories(admin_theme_css PUBLIC .)
target_link_libraries(admin_theme_css PUBLIC puck_core)

if(PUCK_PLAN_ONLY)
    return()
endif()

add_library(ha_switches home_assistant/ha_switches.cpp)
target_include_directories(ha_switches PUBLIC .)
target_link_libraries(ha_switches PUBLIC ha_observer av_sequence)

add_library(denon_face denon/denon_face.cpp denon/denon_poll.cpp denon/denon_dial.cpp
                       denon/player_report.cpp denon/denon_step.cpp)
target_include_directories(denon_face PUBLIC .)
target_link_libraries(denon_face PUBLIC puck_core denon puck_runtime)

add_library(dial_vectors display/dial_vectors.cpp)
target_include_directories(dial_vectors PUBLIC .)
target_link_libraries(dial_vectors PUBLIC puck_face PRIVATE room_config room_panel puck_runtime)
