add_executable(puck_remote_check check.cpp)
target_link_libraries(puck_remote_check PRIVATE image_remote room_config)

if(Python3_Interpreter_FOUND AND Python3_VERSION VERSION_GREATER_EQUAL 3.11)
    add_custom_target(remote_gallery
        COMMAND "${Python3_EXECUTABLE}" -B -m desktop.remotes
            --checker "$<TARGET_FILE:puck_remote_check>" preview --out "${PROJECT_BINARY_DIR}/remotes.html"
        WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}"
        VERBATIM)
endif()
