# Host-only suites run with their own dependencies.
include("${PROJECT_SOURCE_DIR}/third_party/cmake/python.cmake")

function(add_client_tests client)
    set(folder "${PROJECT_SOURCE_DIR}/modules/${client}")
    puck_python(python "${folder}")
    if(EXISTS "${python}")
        # Import packages from their parent, just as an external application would.
        set(workdir "${folder}")
        if(EXISTS "${folder}/__init__.py")
            set(workdir "${PROJECT_SOURCE_DIR}/modules")
        endif()
        add_test(NAME ${client} COMMAND "${python}" -B -m unittest discover -s "${folder}/tests"
            WORKING_DIRECTORY "${workdir}")
        foreach(view IN LISTS ARGN)
            add_test(NAME ${view} COMMAND "${python}" -B "${CMAKE_CURRENT_FUNCTION_LIST_DIR}/integration/${view}.py")
        endforeach()
    endif()
endfunction()

add_client_tests(lg_webos tv_display)
add_client_tests(android_tv)
add_client_tests(cast_status)
add_client_tests(panasonic_bluray)
add_client_tests(heos)
add_client_tests(ha_client)

if(WIN32)
    puck_python(room_python "${PROJECT_SOURCE_DIR}/desktop/room_pc")
    if(EXISTS "${room_python}")
        add_test(NAME room_pc
            COMMAND "${room_python}" -B -m unittest discover -s tests/desktop/room_pc
            WORKING_DIRECTORY "${PROJECT_SOURCE_DIR}")
    endif()
endif()
