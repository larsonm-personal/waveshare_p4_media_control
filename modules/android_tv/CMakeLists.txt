# The Android TV observer is optional. No Python dependency in the puck.
if(NOT ANDROID_TV_PYTHON)
    if(WIN32)
        set(ANDROID_TV_PYTHON "${CMAKE_CURRENT_SOURCE_DIR}/.venv/Scripts/python.exe")
    else()
        set(ANDROID_TV_PYTHON "${CMAKE_CURRENT_SOURCE_DIR}/.venv/bin/python")
    endif()
endif()

if(EXISTS "${ANDROID_TV_PYTHON}")
    add_test(NAME android_tv COMMAND "${ANDROID_TV_PYTHON}" -B -m unittest test_android_tv
        WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}")
endif()
