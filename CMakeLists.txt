cmake_minimum_required(VERSION 3.24)
project(puck LANGUAGES NONE)
enable_testing()
option(PUCK_CORE_ONLY "Test the portable Rust workspace without graphics" OFF)
option(PUCK_PLAN_ONLY "Build offline configuration and planning tools without graphics" OFF)
option(PUCK_BEAMHOUND "Enable the guided, receive-only IR picker in the simulator" ON)
option(DENON_BUILD_EXAMPLES "Build Denon command-line tools" ON)

# Cargo owns the dependency graph and all first-party programs. CMake
# supplies external graphics libraries, IDE targets and CTest integration.
find_program(PUCK_CARGO cargo REQUIRED)
find_package(Python3 3.11 COMPONENTS Interpreter REQUIRED)
set(PUCK_CARGO_TARGET_DIR "${CMAKE_BINARY_DIR}/cargo" CACHE PATH "Host Cargo cache")
set(workspace "${PROJECT_SOURCE_DIR}/rust")
set(cargo_env "CARGO_TARGET_DIR=${PUCK_CARGO_TARGET_DIR}" "PUCK_PYTHON=${Python3_EXECUTABLE}")
set(cargo_profile "$<IF:$<CONFIG:Debug>,debug,release>")
set(bin "${CMAKE_BINARY_DIR}")
if(CMAKE_CONFIGURATION_TYPES)
    string(APPEND bin "/$<CONFIG>")
endif()
if(WIN32)
    set(exe ".exe")
else()
    set(exe "")
endif()

set(packages --workspace)
set(programs)
set(graphics OFF)
set(gfx_targets)
if(NOT PUCK_CORE_ONLY)
    list(APPEND programs puck_config puck_plan puck_remote_check)
endif()
if(PUCK_CORE_ONLY)
    list(APPEND packages --features puck-product/fixtures)
elseif(PUCK_PLAN_ONLY)
    set(packages -p puck-tools -p puck-config -p puck-room -p puck-sim -p puck-dial -p puck-policy)
else()
    enable_language(C)
    enable_language(CXX)
    set(graphics ON)
    add_subdirectory(rust/bridge)
    set(gfx_targets puck_graphics lvgl)
    set_target_properties(${gfx_targets} PROPERTIES ARCHIVE_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/graphics")
    list(APPEND cargo_env "PUCK_GRAPHICS_LIBS=$<TARGET_FILE_DIR:puck_graphics>")
    set(features puck-controller/graphics puck-controller/recording puck-product/graphics puck-product/fixtures puck-desktop/graphics
                 puck-checks/graphics puck-probes/ir-home hid-input/fixtures)
    list(APPEND programs puck_receiver puck_tests dial_trace denon_display_trace
                         denon_step_trace hid_display_trace scene_shutdown ha_switch_tests ir_pack_tests hid_maps)
    if(WIN32)
        list(APPEND programs puck)
    endif()
    if(DENON_BUILD_EXAMPLES)
        list(APPEND programs denon_read denon_set)
    endif()
    if(PUCK_BEAMHOUND)
        include(third_party/cmake/beamhound.cmake)
        list(APPEND features puck-desktop/beamhound)
        list(APPEND programs puck_ir_index ir_picker_tests)
        list(APPEND cargo_env "BEAMHOUND_SOURCE=${beamhound_SOURCE_DIR}")
    endif()
    list(JOIN features "," feature_list)
    list(APPEND packages --features "${feature_list}")
endif()

set(cargo "${CMAKE_COMMAND}" -E env ${cargo_env} "${PUCK_CARGO}")
set(build_args build --locked ${packages} "$<$<NOT:$<CONFIG:Debug>>:--release>")
if(programs)
    # One invocation shares compilation and job scheduling across the tools.
    set(binaries)
    foreach(name IN LISTS programs)
        list(APPEND binaries --bin "${name}")
    endforeach()
    add_custom_target(puck_programs ALL
        COMMAND ${cargo} ${build_args} ${binaries}
        WORKING_DIRECTORY "${workspace}" DEPENDS ${gfx_targets}
        COMMAND_EXPAND_LISTS VERBATIM)
    foreach(name IN LISTS programs)
        add_custom_target(${name} ALL
            COMMAND "${CMAKE_COMMAND}" -E make_directory "${bin}"
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                "${PUCK_CARGO_TARGET_DIR}/${cargo_profile}/${name}${exe}" "${bin}/${name}${exe}"
            DEPENDS puck_programs VERBATIM)
    endforeach()
    add_subdirectory(desktop)
endif()
if(graphics)
    # Timing is opt-in. These targets build only the selected executable.
    foreach(name IN ITEMS puck_bench puck_trace)
        add_custom_target(${name}
            COMMAND ${cargo} ${build_args} --bin "${name}"
            COMMAND "${CMAKE_COMMAND}" -E make_directory "${bin}"
            COMMAND "${CMAKE_COMMAND}" -E copy_if_different
                "${PUCK_CARGO_TARGET_DIR}/${cargo_profile}/${name}${exe}" "${bin}/${name}${exe}"
            WORKING_DIRECTORY "${workspace}" DEPENDS ${gfx_targets}
            COMMAND_EXPAND_LISTS VERBATIM)
    endforeach()
    add_subdirectory(modules/closet_ir)
endif()
add_subdirectory(tests)
