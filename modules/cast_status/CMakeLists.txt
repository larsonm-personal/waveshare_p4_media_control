# Optional host-side tests. Firmware and the C++ simulator do not use Python.
if(NOT CAST_STATUS_PYTHON)
    if(WIN32)
        set(CAST_STATUS_PYTHON "${CMAKE_CURRENT_SOURCE_DIR}/.venv/Scripts/python.exe")
    else()
        set(CAST_STATUS_PYTHON "${CMAKE_CURRENT_SOURCE_DIR}/.venv/bin/python")
    endif()
endif()
if(EXISTS "${CAST_STATUS_PYTHON}")
    add_test(NAME cast_status COMMAND "${CAST_STATUS_PYTHON}" -B -m unittest test_cast_status
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
endif()
