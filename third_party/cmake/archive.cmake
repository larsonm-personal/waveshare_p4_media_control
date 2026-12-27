include_guard(GLOBAL)
include(FetchContent)

# Changes to the catalog must reconfigure an existing build, too.
function(puck_archive_pin name result)
    set(catalog "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/../versions.json")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${catalog}")
    file(READ "${catalog}" pins)
    string(JSON pin GET "${pins}" github "${name}")
    set(${result} "${pin}" PARENT_SCOPE)
endfunction()

function(puck_declare_archive name)
    puck_archive_pin("${name}" pin)
    foreach(field repo ref archive sha256)
        string(JSON ${field} GET "${pin}" "${field}")
    endforeach()
    string(TOUPPER "${name}" upper)
    if(FETCHCONTENT_SOURCE_DIR_${upper})
        message(STATUS "${name}: FETCHCONTENT_SOURCE_DIR_${upper} overrides pinned ${ref}")
    endif()
    if(ref MATCHES "^v?[0-9]+[.]")
        set(ref "refs/tags/${ref}")
    endif()
    FetchContent_Declare(${name}
        URL "https://codeload.github.com/${repo}/${archive}/${ref}"
        URL_HASH "SHA256=${sha256}" ${ARGN})
endfunction()
