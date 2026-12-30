add_custom_target(remote_gallery
    COMMAND "${Python3_EXECUTABLE}" -B -m desktop.remotes
        --checker "${bin}/puck_remote_check${exe}" preview --out "${PROJECT_BINARY_DIR}/remotes.html"
    WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}"
    DEPENDS puck_remote_check VERBATIM)
if(NOT graphics)
    return()
endif()

# Opt-in only. The normal build, tests and simulator never fetch a remote catalog.
set(PUCK_IR_ARCHIVE "" CACHE FILEPATH "Use a previously downloaded OpenInfrared ZIP offline")
set(ir_options)
if(PUCK_IR_ARCHIVE)
    list(APPEND ir_options --archive "${PUCK_IR_ARCHIVE}")
endif()
add_custom_target(ir_catalog
    COMMAND "${Python3_EXECUTABLE}" -B -m desktop.ir.build_ir_menu
            --output "${CMAKE_BINARY_DIR}/ir/menu.json" ${ir_options}
    WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}"
    VERBATIM)
if(PUCK_BEAMHOUND)
    add_custom_target(ir_picker_data
        COMMAND "${Python3_EXECUTABLE}" -B -m desktop.ir.build_ir_picker
                --output "${CMAKE_BINARY_DIR}/ir/picker" ${ir_options}
        WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}"
        VERBATIM)
endif()

if(PUCK_BEAMHOUND)
    option(PUCK_FLIPPER_DATA "Download Flipper Devices IRDB to build an offline search index" OFF)
    if(PUCK_FLIPPER_DATA)
        include("../third_party/cmake/flipper_irdb.cmake")
        add_custom_target(ir_flipper_data
            COMMAND "${bin}/puck_ir_index${exe}" "${flipper_irdb_SOURCE_DIR}/database/categories" "${ir_dir}/flipper.bin"
            DEPENDS puck_ir_index VERBATIM)
    endif()
endif()
