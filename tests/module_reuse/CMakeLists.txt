cmake_minimum_required(VERSION 3.24)
project(remote_example LANGUAGES CXX)

# Also runnable as a separate project with just four module directories.
if(PROJECT_IS_TOP_LEVEL)
    enable_testing()
    set(MODULES_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../modules" CACHE PATH "Exported module directory")
    foreach(module IN ITEMS ui_volume denon ha_observer sequencer)
        add_subdirectory("${MODULES_DIR}/${module}" "${module}")
    endforeach()
    if(TARGET denon_read OR TARGET denon_set)
        message(FATAL_ERROR "Embedding the receiver should not add its CLI programs")
    endif()
endif()

add_executable(remote_example remote.cpp)
target_link_libraries(remote_example PRIVATE volume_dial denon ha_observer av_sequence)
add_test(NAME module_remote COMMAND remote_example)
