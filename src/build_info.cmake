# Generate from the checkout being built, never from the machine running the image.
string(TIMESTAMP day "%Y-%m-%d")
set(revision "Git unavailable")
find_program(git git)
if(git)
    function(read_git name)
        execute_process(COMMAND "${git}" ${ARGN}
            WORKING_DIRECTORY "${CMAKE_CURRENT_LIST_DIR}/.."
            OUTPUT_VARIABLE value OUTPUT_STRIP_TRAILING_WHITESPACE ERROR_QUIET RESULT_VARIABLE result)
        if(result EQUAL 0)
            set(${name} "${value}" PARENT_SCOPE)
        endif()
    endfunction()
    read_git(commit rev-parse --short=8 HEAD)
    if(commit)
        read_git(shallow rev-parse --is-shallow-repository)
        if(shallow STREQUAL "false")
            read_git(count rev-list --count HEAD)
        endif()
        if(NOT count)
            set(count "?")
        endif()
        read_git(changes --no-optional-locks status --porcelain --untracked-files=normal)
        if(changes)
            string(APPEND commit "+")
        endif()
        set(revision "#${count}  |  ${commit}")
    endif()
endif()

# file(CONFIGURE) leaves the timestamp alone when the text has not changed.
file(CONFIGURE OUTPUT "${OUTPUT}" CONTENT [=[
#pragma once
namespace puck {
inline constexpr char buildSummary[] = "Build @day@  |  @revision@";
}
]=] @ONLY)
