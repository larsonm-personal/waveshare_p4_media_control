add_library(wheel_documents wheel_files.cpp button_editor.cpp)
target_include_directories(wheel_documents PUBLIC .)
target_link_libraries(wheel_documents PUBLIC room_config puck_runtime)
