include(sources.cmake)
add_library(live_room ${live_room_sources})
target_include_directories(live_room PUBLIC .)
target_link_libraries(live_room PUBLIC image_remote room_config room_panel puck_face
                                PRIVATE wheel_documents dial_vectors)
