# Reuse the native build's pinned headers without a second download.
include("${CMAKE_CURRENT_LIST_DIR}/archive.cmake")
puck_archive_pin(json json_pin)
string(JSON json_ref GET "${json_pin}" ref)
string(REGEX REPLACE "^v" "" json_version "${json_ref}")
set(deps "${CMAKE_CURRENT_LIST_DIR}/../../build")
find_path(PUCK_JSON_INCLUDE nlohmann/json.hpp
    PATHS "${deps}/_deps/json-src/include" "${deps}/plan-only/_deps/json-src/include"
          "${deps}/deps/json-${json_version}/include"
    NO_DEFAULT_PATH NO_CMAKE_FIND_ROOT_PATH REQUIRED)

# find_path caches the old directory across pin changes. Refuse stale host headers.
set(json_macros "${PUCK_JSON_INCLUDE}/nlohmann/detail/abi_macros.hpp")
foreach(part MAJOR MINOR PATCH)
    file(STRINGS "${json_macros}" line REGEX "^#define NLOHMANN_JSON_VERSION_${part} +[0-9]+")
    string(REGEX MATCH "[0-9]+" json_${part} "${line}")
endforeach()
if(NOT "${json_MAJOR}.${json_MINOR}.${json_PATCH}" VERSION_EQUAL json_version)
    message(FATAL_ERROR "Rebuild the host headers for nlohmann/json ${json_version} and update PUCK_JSON_INCLUDE.")
endif()
