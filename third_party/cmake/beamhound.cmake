# Beamhound's library-independent core. Leave its Linux application and hardware drivers out.
include("${CMAKE_CURRENT_LIST_DIR}/archive.cmake")
puck_declare_archive(beamhound)
FetchContent_MakeAvailable(beamhound)

# Cargo's cxx build script compiles only the upstream core.
configure_file("${beamhound_SOURCE_DIR}/LICENSE" "${CMAKE_CURRENT_BINARY_DIR}/Beamhound-LICENSE.txt" COPYONLY)
