# Beamhound's library-independent core. Leave its Linux application and hardware drivers out.
include("${CMAKE_CURRENT_LIST_DIR}/archive.cmake")
puck_declare_archive(beamhound)
FetchContent_MakeAvailable(beamhound)

set(core "${beamhound_SOURCE_DIR}/src/core")
add_library(beamhound_core STATIC
    "${core}/ir.cpp" "${core}/irfile.cpp" "${core}/index.cpp"
    "${core}/builder.cpp" "${core}/matcher.cpp")
target_compile_features(beamhound_core PUBLIC cxx_std_17)
target_include_directories(beamhound_core PUBLIC "${beamhound_SOURCE_DIR}/src")
if(MSVC)
    target_compile_options(beamhound_core PRIVATE /utf-8 /W3)
endif()
configure_file("${beamhound_SOURCE_DIR}/LICENSE" "${CMAKE_CURRENT_BINARY_DIR}/Beamhound-LICENSE.txt" COPYONLY)
