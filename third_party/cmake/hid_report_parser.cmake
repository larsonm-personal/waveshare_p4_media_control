# The upstream project distributes two source files without a CMake target.
include("${CMAKE_CURRENT_LIST_DIR}/archive.cmake")
puck_declare_archive(hid_report_parser DOWNLOAD_EXTRACT_TIMESTAMP TRUE)
FetchContent_MakeAvailable(hid_report_parser)
if(ESP_PLATFORM)
    # The SDK promotes the upstream parser's warnings to errors, including
    # its unreachable 64-bit copy cases on P4. Keep warnings visible there
    # and keep the SDK's strict flags for the adapter and application.
    set_source_files_properties("${hid_report_parser_SOURCE_DIR}/src/hid_report_parser.cpp"
        PROPERTIES COMPILE_OPTIONS "-Wno-error")
    configure_file("${hid_report_parser_SOURCE_DIR}/LICENSE.txt" "${CMAKE_BINARY_DIR}/hid-parser.LICENSE.txt" COPYONLY)
endif()
target_sources(${input_target} PRIVATE "${hid_report_parser_SOURCE_DIR}/src/hid_report_parser.cpp")
target_include_directories(${input_target} SYSTEM PRIVATE "${hid_report_parser_SOURCE_DIR}/src")
