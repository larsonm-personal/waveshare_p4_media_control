# Optional desktop tool. The C++ targets and the board need no Python client.
if(NOT LG_WEBOS_PYTHON)
    if(WIN32)
        set(LG_WEBOS_PYTHON "${CMAKE_CURRENT_SOURCE_DIR}/.venv/Scripts/python.exe")
    else()
        set(LG_WEBOS_PYTHON "${CMAKE_CURRENT_SOURCE_DIR}/.venv/bin/python")
    endif()
endif()

if(EXISTS "${LG_WEBOS_PYTHON}")
    add_test(NAME lg_webos COMMAND "${LG_WEBOS_PYTHON}" -B -m unittest test_lg_tv
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
endif()
