idf_component_get_property(lvgl_dir lvgl__lvgl COMPONENT_DIR)
set(root "${CMAKE_CURRENT_LIST_DIR}/../../..")
set(web "${root}/modules/local_admin")
set(assets "${CMAKE_CURRENT_BINARY_DIR}/room_assets.h")
file(GLOB dashboard_inputs CONFIGURE_DEPENDS
    "${web}/room/*" "${web}/web/*.js" "${web}/web/*.py" "${web}/web/webmin.css"
    "${root}/desktop/remotes/*.js" "${root}/desktop/firmware/shared/keyboard_usage.js"
    "${root}/desktop/firmware/shared/shell.css")
add_custom_command(OUTPUT "${assets}"
    COMMAND "${python}" -B "${web}/web/pack_room.py" "${assets}" "${lvgl_dir}"
    DEPENDS ${dashboard_inputs} "${lvgl_dir}/src/font/lv_symbol_def.h"
        "${lvgl_dir}/scripts/built_in_font/FontAwesome5-Solid+Brands+Regular.woff"
        "${lvgl_dir}/scripts/built_in_font/Montserrat-Medium.ttf"
    VERBATIM)
target_sources(${COMPONENT_LIB} PRIVATE "${assets}")
