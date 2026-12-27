# IDF scans requirements in script mode before it can run FetchContent.
if(NOT CMAKE_BUILD_EARLY_EXPANSION)
    include("${CMAKE_CURRENT_LIST_DIR}/../../cmake/archive.cmake")
    puck_declare_archive(tinyxml2 SOURCE_SUBDIR no_desktop_project)
    FetchContent_MakeAvailable(tinyxml2)
    configure_file("${tinyxml2_SOURCE_DIR}/LICENSE.txt" "${CMAKE_BINARY_DIR}/tinyxml2.LICENSE.txt" COPYONLY)
endif()

# Compile the upstream translation unit with IDF's flags, without its desktop project.
idf_component_register(SRCS "${tinyxml2_SOURCE_DIR}/tinyxml2.cpp" INCLUDE_DIRS "${tinyxml2_SOURCE_DIR}")
