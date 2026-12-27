# LVGL's bundled ThorVG checks for negative plain chars in its Base64
# reader. The P4 toolchain uses unsigned char. Keep the diagnostic local
# to this source and leave both the library and its char semantics intact.
idf_component_get_property(lvgl_dir lvgl__lvgl COMPONENT_DIR)
idf_component_get_property(lvgl_lib lvgl__lvgl COMPONENT_LIB)
set_property(SOURCE "${lvgl_dir}/src/libs/thorvg/tvgCompressor.cpp"
    TARGET_DIRECTORY "${lvgl_lib}" APPEND PROPERTY COMPILE_OPTIONS -Wno-error=type-limits)
