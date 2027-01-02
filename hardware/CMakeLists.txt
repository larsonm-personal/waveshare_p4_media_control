cmake_minimum_required(VERSION 3.24)

set(IDF_TARGET esp32p4)
set(PROJECT_VER "1")
if(CMAKE_HOST_WIN32)
    # The SDK and managed driver include paths can exceed CreateProcess limits.
    set(CMAKE_NINJA_FORCE_RESPONSE_FILE ON)
endif()
file(TO_CMAKE_PATH "$ENV{WAVESHARE_KNOB_DIR}" knob)
set(common "${knob}/examples/esp-idf/common")
if(NOT EXISTS "${common}/knob_board/project.cmake")
    message(FATAL_ERROR "Set WAVESHARE_KNOB_DIR to the Waveshare example checkout. See hardware/README.md.")
endif()
include("${common}/knob_board/project.cmake")
option(PUCK_LIVE_ROOM "Run the standalone room with ESP-EMU board peripherals" OFF)
option(PUCK_LIVE_UPDATE_TRIAL "Signed updates on isolated ESP-EMU flash" OFF)
if(PUCK_LIVE_UPDATE_TRIAL)
    if(NOT PUCK_LIVE_ROOM OR PUCK_NETWORK_TRIAL OR PUCK_TIMING OR NOT CMAKE_BINARY_DIR MATCHES "/build-live-update$")
        message(FATAL_ERROR "Use only hardware/build-live-update with PUCK_LIVE_ROOM for the signed trial")
    endif()
endif()
option(PUCK_HID_TRIAL "Isolated ESP-EMU keyboard callbacks with a synthetic bond" OFF)
if(PUCK_HID_TRIAL)
    if(NOT PUCK_LIVE_ROOM OR PUCK_BOARD_RELEASE OR PUCK_LIVE_UPDATE_TRIAL OR PUCK_NETWORK_TRIAL
       OR PUCK_TIMING OR NOT CMAKE_BINARY_DIR MATCHES "/build-hid-trial$")
        message(FATAL_ERROR "Use only hardware/build-hid-trial with PUCK_LIVE_ROOM for isolated HID checks")
    endif()
endif()
option(PUCK_NETWORK_TRIAL "Isolated ESP-EMU recovery checks with disposable trust" OFF)
if(PUCK_NETWORK_TRIAL)
    if(NOT PUCK_LIVE_ROOM OR PUCK_BOARD_RELEASE OR PUCK_TIMING OR NOT CMAKE_BINARY_DIR MATCHES "/build-recovery$")
        message(FATAL_ERROR "Use only hardware/build-recovery with PUCK_LIVE_ROOM for the network trial")
    endif()
endif()
option(PUCK_DENON_LOOPBACK "Use a read-only Denon on the chip's own loopback interface" OFF)
option(PUCK_HID_DEMO "Simulate Bluetooth peers and media keys without a radio" OFF)
option(PUCK_DENON_STEP_DEMO "Rehearse one guarded step on the chip's own loopback interface" OFF)
option(PUCK_OTA_DEMO "Signed firmware trials on virtual flash with simulated hosts" OFF)
option(PUCK_BOARD_RELEASE "Factory board image for external signing" OFF)
set(PUCK_BOARD_BLE "off" CACHE STRING "Board Bluetooth trial: off, input, output or dual-experimental")
set_property(CACHE PUCK_BOARD_BLE PROPERTY STRINGS off input output dual-experimental)
if(NOT PUCK_BOARD_BLE STREQUAL "off")
    if(NOT PUCK_BOARD_RELEASE OR NOT PUCK_BOARD_BLE MATCHES "^(input|output|dual-experimental)$"
       OR NOT CMAKE_BINARY_DIR MATCHES "/build-ble(-hmac-[0-5])?$" OR PUCK_HID_TRIAL OR PUCK_NETWORK_TRIAL)
        message(FATAL_ERROR "Use a separate hardware/build-ble board build with input, output or dual-experimental")
    endif()
    set(blue_defaults "${CMAKE_BINARY_DIR}/sdkconfig.ble-defaults")
    file(CONFIGURE OUTPUT "${blue_defaults}" CONTENT
"CONFIG_BT_ENABLED=y
CONFIG_BT_CONTROLLER_DISABLED=y
CONFIG_BT_BLUEDROID_ENABLED=y
CONFIG_BT_BLE_ENABLED=y
CONFIG_BT_BLE_50_FEATURES_SUPPORTED=n
CONFIG_BT_BLE_42_FEATURES_SUPPORTED=y
CONFIG_BT_BLE_42_ADV_EN=y
CONFIG_BT_BLE_42_SCAN_EN=y
CONFIG_BT_GATTC_ENABLE=y
CONFIG_BT_GATTS_ENABLE=y
" @ONLY)
    list(APPEND SDKCONFIG_DEFAULTS "${blue_defaults}")
elseif(CMAKE_BINARY_DIR MATCHES "/build-ble(-hmac-[0-5])?$")
    message(FATAL_ERROR "Keep the ordinary release outside build-ble")
endif()
set(PUCK_GRAPHICS "off" CACHE STRING "Board graphics trial only, see docs/p4-graphics.md")
if(NOT PUCK_GRAPHICS STREQUAL "off")
    if(NOT PUCK_BOARD_RELEASE OR NOT PUCK_GRAPHICS MATCHES "^(50|96|128|direct|full)(-ppa)?$")
        message(FATAL_ERROR "Graphics trials require a board build and 50, 96, 128, direct or full with optional -ppa")
    endif()
endif()
if(PUCK_LIVE_ROOM)
    if(PUCK_BOARD_RELEASE OR PUCK_OTA_DEMO OR PUCK_DENON_LOOPBACK OR PUCK_DENON_STEP_DEMO OR PUCK_HID_DEMO OR PUCK_DIAL_DEFAULTS)
        message(FATAL_ERROR "Use a separate build directory for the live room.")
    endif()
    # ESP-IDF keeps previously generated choices ahead of new defaults.
    # Give changed emulator defaults a fresh output, even on a hot reload.
    # The board's menuconfig file (including its USB IDs) stays independent.
    file(SHA256 "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.live" live_hash)
    file(SHA256 "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.room" room_hash)
    string(SHA256 profile "${live_hash}${room_hash}")
    string(SUBSTRING "${profile}" 0 12 profile)
    set(SDKCONFIG "${CMAKE_BINARY_DIR}/sdkconfig.live-${profile}")
    list(APPEND SDKCONFIG_DEFAULTS "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.live")
    list(APPEND SDKCONFIG_DEFAULTS "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.room")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS
        "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.live" "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.room")
endif()
set(PUCK_HMAC_SLOT "none" CACHE STRING "Pre-provisioned P4 HMAC_UP key slot for protected NVS")
if(NOT "${PUCK_HMAC_SLOT}" STREQUAL "none")
    if(NOT PUCK_BOARD_RELEASE OR NOT "${PUCK_HMAC_SLOT}" MATCHES "^[0-5]$" OR
       NOT CMAKE_BINARY_DIR MATCHES "/build-(release|ble)-hmac-${PUCK_HMAC_SLOT}$")
        message(FATAL_ERROR "Use the board release tool and a separate build for each provisioned HMAC slot")
    endif()
endif()
if(PUCK_HMAC_SLOT STREQUAL "none" AND CMAKE_BINARY_DIR MATCHES "/build-ble-hmac-[0-5]$")
    message(FATAL_ERROR "Choose the provisioned HMAC slot for this Bluetooth build")
endif()
if(PUCK_BOARD_RELEASE AND PUCK_OTA_DEMO)
    message(FATAL_ERROR "Release and simulator firmware are different profiles.")
endif()
if(PUCK_OTA_DEMO OR PUCK_BOARD_RELEASE OR PUCK_LIVE_UPDATE_TRIAL)
    if(PUCK_DENON_LOOPBACK OR PUCK_DENON_STEP_DEMO OR PUCK_HID_DEMO OR PUCK_DIAL_DEFAULTS)
        message(FATAL_ERROR "Signed builds require the factory wheel and exclude equipment demos.")
    endif()
    if(NOT PUCK_OTA_VERSION)
        message(FATAL_ERROR "Set a version through the release or simulator build tool.")
    endif()
    set(SDKCONFIG "${CMAKE_BINARY_DIR}/sdkconfig")
    list(APPEND SDKCONFIG_DEFAULTS "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.signed")
    if(PUCK_OTA_DEMO)
        list(APPEND SDKCONFIG_DEFAULTS "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.ota" "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.room")
    elseif(PUCK_BOARD_RELEASE)
        list(APPEND EXTRA_COMPONENT_DIRS "${CMAKE_CURRENT_LIST_DIR}/main/usb/puck_usb")
        if(NOT PUCK_GRAPHICS STREQUAL "off")
            # Runtime accounting affects every context switch. Never reuse
            # this generated config for an uninstrumented release.
            set(SDKCONFIG "${CMAKE_BINARY_DIR}/sdkconfig.graphics")
            set(stats_defaults "${CMAKE_BINARY_DIR}/sdkconfig.graphics-defaults")
            file(CONFIGURE OUTPUT "${stats_defaults}" CONTENT
"CONFIG_FREERTOS_GENERATE_RUN_TIME_STATS=y
CONFIG_FREERTOS_RUN_TIME_STATS_USING_ESP_TIMER=y
CONFIG_FREERTOS_RUN_TIME_COUNTER_TYPE_U64=y
" @ONLY)
            list(APPEND SDKCONFIG_DEFAULTS "${stats_defaults}")
        elseif(PUCK_BOARD_BLE STREQUAL "off")
            set(SDKCONFIG "${CMAKE_BINARY_DIR}/sdkconfig.board")
        else()
            set(SDKCONFIG "${CMAKE_BINARY_DIR}/sdkconfig.ble")
        endif()
        if(NOT "${PUCK_HMAC_SLOT}" STREQUAL "none")
            set(protection "${CMAKE_BINARY_DIR}/sdkconfig.protected")
            file(WRITE "${protection}" "CONFIG_NVS_ENCRYPTION=y\nCONFIG_NVS_SEC_KEY_PROTECT_USING_HMAC=y\nCONFIG_NVS_SEC_HMAC_EFUSE_KEY_ID=${PUCK_HMAC_SLOT}\n")
            list(APPEND SDKCONFIG_DEFAULTS "${protection}")
        endif()
        list(APPEND SDKCONFIG_DEFAULTS "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.usb"
             "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.live" "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.room")
    endif()
    set(PROJECT_VER "${PUCK_OTA_VERSION}")
elseif(NOT PUCK_LIVE_ROOM)
    # Keep older shared sdkconfig settings out of each demo output.
    file(SHA256 "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.demo" demo_hash)
    string(SUBSTRING "${demo_hash}" 0 12 profile)
    set(SDKCONFIG "${CMAKE_BINARY_DIR}/sdkconfig.demo-${profile}")
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.demo")
    list(APPEND SDKCONFIG_DEFAULTS "${CMAKE_CURRENT_LIST_DIR}/sdkconfig.demo")
endif()
if((PUCK_DENON_LOOPBACK AND PUCK_DENON_STEP_DEMO) OR (PUCK_HID_DEMO AND (PUCK_DENON_LOOPBACK OR PUCK_DENON_STEP_DEMO)))
    message(FATAL_ERROR "Select only one simulated equipment variant.")
endif()
list(APPEND EXTRA_COMPONENT_DIRS "${common}/knob_wireless")
# The Waveshare CMake helper starts a new list, so restore Board Manager's
# generated defaults last, including its bootloader size settings.
list(APPEND SDKCONFIG_DEFAULTS
    "${common}/knob_wireless/sdkconfig.defaults.wireless"
    "${CMAKE_CURRENT_LIST_DIR}/components/gen_bmgr_codes/board_manager.defaults")

# Board and emulated live builds share the application and room modules.
if(PUCK_BOARD_RELEASE)
    set(PUCK_LIVE_ROOM ON)
endif()
include($ENV{IDF_PATH}/tools/cmake/project.cmake)
idf_build_set_property(MINIMAL_BUILD ON)
idf_build_set_property(PUCK_LIVE_UPDATE_TRIAL "${PUCK_LIVE_UPDATE_TRIAL}")
idf_build_set_property(PUCK_HID_TRIAL "${PUCK_HID_TRIAL}")
idf_build_set_property(PUCK_NETWORK_TRIAL "${PUCK_NETWORK_TRIAL}")
idf_build_set_property(PUCK_LIVE_ROOM "${PUCK_LIVE_ROOM}")
idf_build_set_property(PUCK_DENON_LOOPBACK "${PUCK_DENON_LOOPBACK}")
idf_build_set_property(PUCK_HID_DEMO "${PUCK_HID_DEMO}")
idf_build_set_property(PUCK_DENON_STEP_DEMO "${PUCK_DENON_STEP_DEMO}")
idf_build_set_property(PUCK_OTA_DEMO "${PUCK_OTA_DEMO}")
idf_build_set_property(PUCK_BOARD_BLE "${PUCK_BOARD_BLE}")
idf_build_set_property(PUCK_BOARD_RELEASE "${PUCK_BOARD_RELEASE}")
idf_build_set_property(PUCK_GRAPHICS "${PUCK_GRAPHICS}")
if(PUCK_OTA_DEMO OR PUCK_BOARD_RELEASE OR PUCK_LIVE_ROOM)
    idf_build_set_property(DEPENDENCIES_LOCK "${CMAKE_BINARY_DIR}/dependencies.lock")
endif()
project(media_puck)
if(NOT PUCK_BOARD_BLE STREQUAL "off" AND (NOT CONFIG_BT_BLUEDROID_ENABLED OR
    NOT CONFIG_BT_BLE_42_SCAN_EN OR NOT CONFIG_BT_BLE_42_ADV_EN OR NOT CONFIG_BT_BLE_SMP_BOND_NVS_FLASH OR
    NOT CONFIG_BT_GATTC_ENABLE OR NOT CONFIG_BT_GATTS_ENABLE OR NOT CONFIG_ESP_EXT_CONN_BT_ENABLE
    OR NOT CONFIG_ESP_EXT_CONN_WIFI_ENABLE OR NOT CONFIG_BT_CONTROLLER_DISABLED))
    message(FATAL_ERROR "Expected external Bluedroid and Wi-Fi on the board SDIO transport")
endif()
if(PUCK_BOARD_RELEASE)
    if("${PUCK_HMAC_SLOT}" STREQUAL "none")
        if(CONFIG_NVS_ENCRYPTION)
            message(FATAL_ERROR "Encrypted storage requires an explicit provisioned key slot")
        endif()
    elseif(NOT CONFIG_NVS_ENCRYPTION OR NOT CONFIG_NVS_SEC_KEY_PROTECT_USING_HMAC OR
           NOT "${CONFIG_NVS_SEC_HMAC_EFUSE_KEY_ID}" STREQUAL "${PUCK_HMAC_SLOT}")
        message(FATAL_ERROR "Board storage configuration does not match the provisioned key slot")
    endif()
endif()
if(PUCK_LIVE_ROOM OR PUCK_BOARD_RELEASE)
    include(../third_party/cmake/lvgl_idf.cmake)
    # Keep the SDK size profile and optimize the renderer for sustained
    # touch motion. See the paired comparison in docs/rust-results.md.
    target_compile_options(${lvgl_lib} PRIVATE -O2)
endif()
