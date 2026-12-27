# Generate only the public test fixture. Never search for a local library.
function(add_ir_fixture target python)
    set(tests "${CMAKE_CURRENT_FUNCTION_LIST_DIR}")
    set(output "${CMAKE_CURRENT_BINARY_DIR}/fixture.local.h")
    add_custom_command(OUTPUT "${output}"
        COMMAND "${python}" -B -m modules.closet_ir.tests.pack_sample "${output}"
        WORKING_DIRECTORY "${tests}/../../.."
        DEPENDS "${tests}/pack_sample.py" "${tests}/../ir_pack.py" "${tests}/../ir_pack.h.in"
                "${tests}/../ir_trial.py" "${tests}/../ir_library.py" "${tests}/../waveform.py"
                "${tests}/../ir_button.py"
        VERBATIM)
    target_sources(${target} PRIVATE "${output}")
    target_include_directories(${target} PRIVATE "${CMAKE_CURRENT_BINARY_DIR}")
    target_compile_features(${target} PRIVATE cxx_std_17)
endfunction()
