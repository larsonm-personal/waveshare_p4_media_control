if(TARGET nlohmann_json::nlohmann_json)
    return()
endif()

include("${CMAKE_CURRENT_LIST_DIR}/archive.cmake")
puck_declare_archive(json)
FetchContent_MakeAvailable(json)
