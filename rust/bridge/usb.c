// TinyUSB owns class drivers, endpoint descriptors and USB callbacks.
// Descriptors must stay live until tinyusb_driver_uninstall returns.
#include "media_sdk.h"
#include <esp_partition.h>
#include <tinyusb.h>
#include <tinyusb_default_config.h>
#include <tinyusb_msc.h>
#include <tusb.h>
#include <wear_levelling.h>

void media_usb_ids(uint16_t* ids) {
    ids[0] = CONFIG_PUCK_USB_VID;
    ids[1] = CONFIG_PUCK_USB_TOOL_PID;
    ids[2] = CONFIG_PUCK_USB_DRIVE_PID;
}

static const char english[] = {9, 4};
static const char* names[] = {english, "Media puck", NULL, NULL, "Firmware upload"};
static tusb_desc_device_t device = {.bLength = sizeof(tusb_desc_device_t),
                                    .bDescriptorType = TUSB_DESC_DEVICE,
                                    .bMaxPacketSize0 = 64,
                                    .bcdDevice = 0x0100,
                                    .iManufacturer = 1,
                                    .iProduct = 2,
                                    .iSerialNumber = 3,
                                    .bNumConfigurations = 1};
static const tusb_desc_device_qualifier_t qualifier = {.bLength = sizeof(tusb_desc_device_qualifier_t),
                                                       .bDescriptorType = TUSB_DESC_DEVICE_QUALIFIER,
                                                       .bcdUSB = 0x0200,
                                                       .bMaxPacketSize0 = 64,
                                                       .bNumConfigurations = 1};
#define PUCK_BULK(packet)                                                                                    \
    {TUD_CONFIG_DESCRIPTOR(1, 1, 0, TUD_CONFIG_DESC_LEN + TUD_VENDOR_DESC_LEN, 0, 100),                      \
     TUD_VENDOR_DESCRIPTOR(0, 4, 0x01, 0x81, packet)}
#define PUCK_DISK(packet)                                                                                    \
    {TUD_CONFIG_DESCRIPTOR(1, 1, 0, TUD_CONFIG_DESC_LEN + TUD_MSC_DESC_LEN, 0, 100),                         \
     TUD_MSC_DESCRIPTOR(0, 0, 0x01, 0x81, packet)}
static const uint8_t bulk_fs[] = PUCK_BULK(64), bulk_hs[] = PUCK_BULK(512);
static const uint8_t disk_fs[] = PUCK_DISK(64), disk_hs[] = PUCK_DISK(512);

// One WinUSB function. No browser landing page or extra virtual serial port.
static const struct __attribute__((packed)) {
    uint16_t header[5], config[4], function[4], feature[2];
    char compatible[8], sub[8];
    uint16_t property[4], name[21], length, value[40];
} winusb = {.header = {10, 0, 0, 0x0603, 178},
            .config = {8, 1, 0, 168},
            .function = {8, 2, 0, 160},
            .feature = {20, 3},
            .compatible = "WINUSB",
            .sub = {0},
            .property = {132, 4, 7, 42},
            .name = u"DeviceInterfaceGUIDs",
            .length = 80,
            .value = u"{083DF90A-E6F5-45D2-847F-7FEB71844E7E}"};
_Static_assert(sizeof(winusb) == 178, "WinUSB descriptor length changed");
static const uint8_t bos[] = {TUD_BOS_DESCRIPTOR(TUD_BOS_DESC_LEN + TUD_BOS_MICROSOFT_OS_DESC_LEN, 1),
                              TUD_BOS_MS_OS_20_DESCRIPTOR(sizeof(winusb), 2)};
uint8_t const* tud_descriptor_bos_cb(void) {
    return device.bcdUSB == 0x0210 ? bos : NULL;
}
bool tud_vendor_control_xfer_cb(uint8_t port, uint8_t stage, const tusb_control_request_t* req) {
    if (stage != CONTROL_STAGE_SETUP)
        return true;
    if (device.bcdUSB != 0x0210 || req->bmRequestType != 0xc0 || req->bRequest != 2 || req->wIndex != 7)
        return false;
    return tud_control_xfer(port, req, (void*)&winusb, sizeof(winusb));
}

// TinyUSB callbacks have SDK-defined mutable event pointers.
// cppcheck-suppress constParameterCallback
static void state(tinyusb_event_t* e, void* arg) {
    (void)arg;
    if (e->id == TINYUSB_EVENT_DETACHED)
        media_usb_event(MEDIA_USB_EVENT_DETACHED);
}
// cppcheck-suppress constParameterCallback
static void ownership(tinyusb_msc_storage_handle_t handle, tinyusb_msc_event_t* e, void* arg) {
    (void)handle;
    (void)arg;
    if (e->id == TINYUSB_MSC_EVENT_MOUNT_START)
        return;
    if (e->id != TINYUSB_MSC_EVENT_MOUNT_COMPLETE)
        media_usb_event(MEDIA_USB_EVENT_FAILED);
    else if (e->mount_point == TINYUSB_MSC_STORAGE_MOUNT_USB)
        media_usb_event(MEDIA_USB_EVENT_HOST);
    // On unplug TinyUSB clears its configuration before returning the
    // medium to the app, then reports detach. Only an eject returns it
    // while configured. Initial registration is also unconfigured.
    else if (tud_mounted())
        media_usb_event(MEDIA_USB_EVENT_RETURNED);
    else
        media_usb_event(MEDIA_USB_EVENT_LOCAL);
}
int32_t media_usb_mount(void) {
    const esp_partition_t* p =
        esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_DATA_FAT, "update");
    wl_handle_t drive = WL_INVALID_HANDLE;
    if (!p || wl_mount(p, &drive) != ESP_OK)
        return -1;
    return drive;
}
bool media_usb_storage(int32_t drive, void** storage) {
    tinyusb_msc_driver_config_t cfg = {.callback = ownership};
    if (tinyusb_msc_install_driver(&cfg) != ESP_OK)
        return false;
    tinyusb_msc_storage_config_t disk = {
        .medium.wl_handle = drive,
        .mount_point = TINYUSB_MSC_STORAGE_MOUNT_USB,
        .fat_fs = {.base_path = "/drive", .do_not_format = true, .config.max_files = 3}};
    tinyusb_msc_storage_handle_t handle = NULL;
    if (tinyusb_msc_new_storage_spiflash(&disk, &handle) != ESP_OK) {
        tinyusb_msc_uninstall_driver();
        return false;
    }
    *storage = handle;
    return tinyusb_msc_set_storage_mount_point(handle, TINYUSB_MSC_STORAGE_MOUNT_APP) == ESP_OK;
}
bool media_usb_returned(void* storage) {
    tinyusb_msc_mount_point_t owner;
    return tinyusb_msc_get_storage_mount_point(storage, &owner) == ESP_OK &&
           owner == TINYUSB_MSC_STORAGE_MOUNT_APP;
}
bool media_usb_start(bool drive, uint16_t vid, uint16_t pid, const char* serial) {
    device.idVendor = vid;
    device.idProduct = pid;
    device.bcdUSB = drive ? 0x0200 : 0x0210;
    names[2] = drive ? "USB drive" : "USB tool";
    names[3] = serial;
    tinyusb_config_t cfg = TINYUSB_DEFAULT_CONFIG(state, NULL);
    cfg.descriptor.device = &device;
    cfg.descriptor.qualifier = &qualifier;
    cfg.descriptor.string = names;
    cfg.descriptor.string_count = sizeof(names) / sizeof(names[0]);
    cfg.descriptor.full_speed_config = drive ? disk_fs : bulk_fs;
    cfg.descriptor.high_speed_config = drive ? disk_hs : bulk_hs;
    return tinyusb_driver_install(&cfg) == ESP_OK;
}
size_t media_usb_read(uint8_t* data, size_t len) {
    return tud_vendor_read(data, len);
}
void tud_vendor_tx_cb(uint8_t index, uint32_t bytes) {
    if (index == 0 && bytes != 0)
        media_usb_sent(bytes);
}
size_t media_usb_send(const uint8_t* data, size_t len) {
    size_t sent = tud_vendor_write(data, len);
    tud_vendor_write_flush();
    return sent;
}
