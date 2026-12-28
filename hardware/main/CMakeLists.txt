idf_build_get_property(live PUCK_LIVE_ROOM)
idf_build_get_property(loopback PUCK_DENON_LOOPBACK)
idf_build_get_property(hid PUCK_HID_DEMO)
idf_build_get_property(step PUCK_DENON_STEP_DEMO)
idf_build_get_property(ota PUCK_OTA_DEMO)
idf_build_get_property(release PUCK_BOARD_RELEASE)
if(loopback OR step)
    set(receiver_libs denon esp_http_server esp_netif esp_event)
elseif(hid)
    set(room_libs hid_sim)
else()
    set(room_libs nvs_flash)
endif()
if(ota OR release)
    set(extra_sources updates/signed_app.cpp)
    set(ota_libs firmware_update)
    if(release)
        list(APPEND ota_libs puck_usb)
    endif()
endif()
if(ota OR release OR live)
    set(config "../../modules/room_config")
    set(pages "../../modules/page_config")
    set(files "../../modules/wheel_files")
    include("${CMAKE_CURRENT_LIST_DIR}/${config}/factory.cmake")
    include("${CMAKE_CURRENT_LIST_DIR}/../../third_party/cmake/json_idf.cmake")
    set(wheel_sources "../../adapters/display/dial_vectors.cpp" "${files}/wheel_files.cpp" "${files}/button_editor.cpp" "${config}/scene_config.cpp"
        "${config}/scene_properties.cpp" "${config}/legacy_scenes.cpp" "${CMAKE_CURRENT_BINARY_DIR}/factory.cpp"
        "${pages}/page_config.cpp" "${pages}/action_json.cpp" "${pages}/regions_json.cpp" "${pages}/content_json.cpp" "${pages}/shortcut_json.cpp" "${pages}/equipment_json.cpp" "${pages}/ir_button.cpp" "${pages}/theme_config.cpp"
        "../../modules/switch_plan/switch_config.cpp")
endif()
if(live)
    list(APPEND room_libs esp_app_format remote_store)
    include("../../modules/live_room/sources.cmake")
    list(APPEND extra_sources ${wheel_sources} remote_drawing.cpp ${live_room_sources})
    include("${CMAKE_CURRENT_LIST_DIR}/room/sources.cmake")
elseif(ota)
    set(remote "../../modules/image_remote")
    list(APPEND wheel_sources "${remote}/bindings.cpp" "${remote}/profile.cpp" "${remote}/geometry.cpp"
         usb/handset_review.cpp remote_store/records.cpp "${remote}/artwork.cpp")
    set(admin "../../modules/local_admin")
    set(wifi "../../modules/wifi_settings")
    set(secrets "../../modules/device_secret")
    set(ha "../../modules/ha_enrollment")
    list(APPEND wheel_sources storage/wheel_store.cpp storage/restore.cpp usb/wheel_drive.cpp usb/handsets.cpp usb/files.cpp)
    list(APPEND ota_libs espressif__zlib tinyxml2)
    list(APPEND extra_sources
        ${wheel_sources} updates/update_view.cpp updates/panel.cpp updates/session.cpp updates/installation.cpp
        usb/drive.cpp usb/volume.cpp settings/setup.cpp settings/account.cpp settings/import.cpp
        "../../adapters/display/admin_theme.cpp"
        "${secrets}/device_secret.cpp" "${secrets}/entry_file.cpp"
        "${ha}/enrollment.cpp" "${ha}/account_files.cpp" "${ha}/switch_links.cpp"
        "${wifi}/settings.cpp" "${wifi}/seal.cpp" "${wifi}/entry.cpp")
    list(APPEND ota_libs esp_wifi mbedtls espressif__cjson esp_hw_support espp__ota esp_partition fatfs)
    set(entry_files "${ha}/home_assistant_token_entry.template.json" "${wifi}/wifi_password_entry.template.json")
endif()
if(release)
    list(APPEND extra_sources physical/board.cpp updates/update_view.cpp updates/panel.cpp
         updates/session.cpp updates/installation.cpp usb/device.cpp usb/wheel_drive.cpp usb/drive.cpp
         settings/setup.cpp settings/account.cpp settings/import.cpp "${admin}/station.cpp")
    list(APPEND ota_libs espp__usb_device espp__ota esp_partition bootloader_support)
endif()
if(NOT live AND NOT hid AND NOT step AND NOT loopback AND NOT ota)
    set(station_info ON)
    list(APPEND extra_sources "../../modules/local_admin/station.cpp")
    list(APPEND room_libs esp_netif esp_wifi)
endif()
if(ota)
    include("${CMAKE_CURRENT_LIST_DIR}/../../tests/board/board.cmake")
    list(APPEND extra_sources webmin/server.cpp webmin/view.cpp webmin/home_assistant.cpp
        "${ha}/discovery.cpp" "${ha}/ha_https.cpp" "../../modules/ha_observer/ha_observer.cpp"
        "../../adapters/home_assistant/ha_switches.cpp" "../../adapters/home_assistant/ha_esp.cpp"
        "${admin}/web_page.cpp" "${admin}/certificate.cpp" "${admin}/credentials.cpp"
        "${admin}/portal.cpp" "${admin}/station.cpp")
    list(APPEND ota_libs ha_discovery esp-tls esp_https_server esp_http_client esp_netif esp_event lwip)
    idf_component_get_property(lvgl_dir lvgl__lvgl COMPONENT_DIR)
    set(fonts "${lvgl_dir}/scripts/built_in_font")
    set(icons "${CMAKE_BINARY_DIR}/dial-icons.woff")
    set(text_font "${fonts}/Montserrat-Medium.ttf")
    set(packed_font "${CMAKE_BINARY_DIR}/Montserrat-Medium.ttf.gz")
    set(admin_font "${packed_font}" "${icons}")
    set(web "${admin}/web")
    set(admin_pages "${web}/webmin.html" "${web}/webmin.css"
        "${fonts}/font_license/Montserrat/OFL.txt" "${fonts}/font_license/FontAwesome5/LICENSE.txt")
endif()
idf_component_register(SRCS "main.cpp" "knob.cpp" ${extra_sources}
    PRIV_REQUIRES knob_board knob_wireless esp_driver_gpio esp_timer room_sim ${receiver_libs} ${room_libs} ${ota_libs}
    EMBED_FILES ${admin_font}
    EMBED_TXTFILES ${entry_files} ${test_files} ${admin_pages})
if(station_info)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_STATION_INFO=1)
    target_include_directories(${COMPONENT_LIB} PRIVATE "../../modules/local_admin")
endif()
if(ota OR live)
    # The update UI must be available even with missing or corrupt user files.
    idf_build_get_property(python PYTHON)
    include("../../modules/setup_layout/build.cmake")
    add_setup_layout(${COMPONENT_LIB} "${python}")
    set(profiles "${CMAKE_CURRENT_LIST_DIR}/../../modules/image_remote/profiles")
    file(GLOB pairs CONFIGURE_DEPENDS "${profiles}/*/profile.jsonc" "${profiles}/*/face.svg")
    set(pack "${CMAKE_CURRENT_LIST_DIR}/usb/compile_handsets.py")
    set(stock "${CMAKE_CURRENT_BINARY_DIR}/factory_handsets.h")
    add_custom_command(OUTPUT "${stock}"
        COMMAND "${python}" -B "${pack}" "${stock}" ${pairs}
        DEPENDS "${pack}" ${pairs} VERBATIM)
    target_sources(${COMPONENT_LIB} PRIVATE "${stock}")
    set_source_files_properties("../../modules/setup_layout/setup_layout.cpp" PROPERTIES COMPILE_OPTIONS "-Os")
    target_include_directories(${COMPONENT_LIB} PRIVATE "${CMAKE_CURRENT_BINARY_DIR}" "${CMAKE_BINARY_DIR}" "${CMAKE_CURRENT_LIST_DIR}"
        "${wifi}" "${ha}" "${secrets}")
endif()
if(ota OR release OR live)
    set_source_files_properties(${wheel_sources} PROPERTIES COMPILE_OPTIONS "-Os")
    target_include_directories(${COMPONENT_LIB} SYSTEM PRIVATE "${PUCK_JSON_INCLUDE}")
    target_include_directories(${COMPONENT_LIB} PRIVATE "../../adapters" "../../modules/image_remote" "${config}" "${pages}" "${files}")
endif()
if(live)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_LIVE_ROOM=1)
    if(release)
        target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_BOARD_RELEASE=1)
    else()
        target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_EMULATOR=1)
        target_link_options(${COMPONENT_LIB} INTERFACE "-Wl,--wrap=esp_fill_random")
    endif()
    target_include_directories(${COMPONENT_LIB} PRIVATE ${room_includes})
    include("${CMAKE_CURRENT_LIST_DIR}/room/dashboard.cmake")
    set_source_files_properties(${extra_sources} PROPERTIES COMPILE_OPTIONS "-Os")
    target_include_directories(${COMPONENT_LIB} PRIVATE "../../modules/live_room" "${CMAKE_CURRENT_LIST_DIR}")
elseif(ota)
    # The OTA simulator also carries a virtual LAN, storage and test clients.
    # Build these and the admin code for size. The dial and display keep their normal flags.
    set_source_files_properties(${extra_sources} PROPERTIES COMPILE_OPTIONS "-Os")
    set(web_dir "${CMAKE_CURRENT_LIST_DIR}/${web}")
    set(scripts "${CMAKE_CURRENT_BINARY_DIR}/web_scripts.h")
    file(GLOB script_inputs CONFIGURE_DEPENDS "${web_dir}/*.js")
    add_custom_command(OUTPUT "${scripts}"
        COMMAND "${python}" -B "${web_dir}/pack_scripts.py" "${scripts}"
        DEPENDS "${web_dir}/pack_scripts.py" "${web_dir}/webmin.html" ${script_inputs} VERBATIM)
    target_sources(${COMPONENT_LIB} PRIVATE "${scripts}")
    set(icon_builder "${CMAKE_CURRENT_LIST_DIR}/${web}/dial_icons.py")
    set(icon_font "${fonts}/FontAwesome5-Solid+Brands+Regular.woff")
    set(symbols "${lvgl_dir}/src/font/lv_symbol_def.h")
    add_custom_command(OUTPUT "${icons}" "${packed_font}"
        COMMAND "${python}" "${icon_builder}" "${icon_font}" "${symbols}" "${icons}" "${text_font}" "${packed_font}"
        DEPENDS "${icon_builder}" "${icon_font}" "${symbols}" "${text_font}"
        VERBATIM)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_OTA_DEMO=1)
    target_include_directories(${COMPONENT_LIB} PRIVATE "${trial}" "${admin}" "../../modules/ha_observer")
endif()

set(root "${CMAKE_CURRENT_LIST_DIR}/../..")
if(hid OR ota)
    target_include_directories(${COMPONENT_LIB} PRIVATE "${root}/tests/hid_display")
endif()
target_include_directories(${COMPONENT_LIB} PRIVATE "${root}/src/tests")
if(loopback OR step)
    target_sources(${COMPONENT_LIB} PRIVATE "${root}/adapters/denon/denon_face.cpp")
    target_include_directories(${COMPONENT_LIB} PRIVATE "${root}/adapters"
        "${root}/modules/denon/tests" "${root}/tests/denon_display")
endif()
if(loopback)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_DENON_LOOPBACK=1)
    target_sources(${COMPONENT_LIB} PRIVATE
        "${root}/adapters/denon/denon_poll.cpp" "${root}/adapters/denon/denon_dial.cpp"
        "${root}/adapters/denon/player_report.cpp"
        "${root}/tests/denon_display/receiver.cpp" "${root}/tests/denon_display/board_receiver.cpp")
elseif(step)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_DENON_STEP_DEMO=1)
    target_sources(${COMPONENT_LIB} PRIVATE "${root}/adapters/denon/denon_step.cpp"
        "${root}/tests/denon_display/step/board_step.cpp")
elseif(hid)
    target_compile_definitions(${COMPONENT_LIB} PRIVATE PUCK_HID_DEMO=1)
else()
    target_sources(${COMPONENT_LIB} PRIVATE "storage/display_nvs.cpp")
endif()
