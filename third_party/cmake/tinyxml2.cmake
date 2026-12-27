include("${CMAKE_CURRENT_LIST_DIR}/archive.cmake")

if(NOT TARGET tinyxml2::tinyxml2)
    set(tinyxml2_BUILD_TESTING OFF)
    puck_declare_archive(tinyxml2)
    FetchContent_MakeAvailable(tinyxml2)
endif()
