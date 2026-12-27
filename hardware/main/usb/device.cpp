// Physical port. Only the worker owns the driver and the flash writer.
// TinyUSB callbacks report ownership or copy bytes into a bounded FIFO.
#include "link.h"
#include "drive.h"
#include "volume.h"
#include <usb_device.hpp>
#include <usb_upload.h>
#include <esp_mac.h>
#include <esp_timer.h>
#include <freertos/FreeRTOS.h>
#include <freertos/stream_buffer.h>
#include <freertos/task.h>
#include <memory>
#include <cstdio>

namespace maintenance::link {
namespace {
using Device = espp::UsbDevice;
std::unique_ptr<Device> device;
StreamBufferHandle_t fifo{};
std::atomic<bool> detached, overflow;
enum class Medium { waiting, host, returned, error };
std::atomic<Medium> medium;

uint16_t productId(Path path) {
    return path == Path::drive ? CONFIG_PUCK_USB_DRIVE_PID : CONFIG_PUCK_USB_TOOL_PID;
}

void ownership(size_t, Device::MscEvent event, Device::MscOwner owner) {
    if (event == Device::MscEvent::OwnerChangeStarted)
        return;
    if (event != Device::MscEvent::OwnerChanged) {
        medium = Medium::error;
        return;
    }
    if (owner == Device::MscOwner::Host)
        medium = Medium::host;
    else if (medium == Medium::host)
        medium = Medium::returned;
}

bool attach(Path path) {
    Device::Config config;
    config.vid = CONFIG_PUCK_USB_VID;
    config.pid = productId(path);
    // UsbDevice defaults to the high-speed controller on the ESP32-P4.
    config.manufacturer = "Media puck";
    config.product = firmware::name(path);
    config.connect_on_initialize = false;
    uint8_t mac[6];
    if (esp_efuse_mac_get_default(mac) != ESP_OK)
        return false;
    char serial[13];
    std::snprintf(serial, sizeof(serial), "%02x%02x%02x%02x%02x%02x", mac[0], mac[1], mac[2], mac[3], mac[4],
                  mac[5]);
    config.serial_number = serial;
    detached = false;
    if (path == Path::drive) {
        medium = Medium::waiting;
        auto& msc = config.msc.emplace();
        msc.media.emplace_back();
        auto& volume = msc.media.front();
        volume.partition_label = drive::partitionLabel;
        volume.base_path = drive::root;
        volume.volume_label = "PUCKUPDATE";
        volume.format_if_unformatted = false;
        msc.on_event = ownership;
    } else {
        fifo = xStreamBufferCreate(8192, 1);
        if (!fifo)
            return false;
        overflow = false;
        auto& vendor = config.vendor.emplace();
        vendor.interface_name = "Firmware upload";
        vendor.landing_page_url.clear();
        vendor.rx_chunk_size = 512;
        vendor.on_receive = [](firmware::Bytes packet) {
            if (xStreamBufferSend(fifo, packet.data(), packet.size(), 0) != packet.size())
                overflow = true;
        };
    }
    device = std::make_unique<Device>(config);
    device->set_unmount_callback([] { detached = true; });
    std::error_code error;
    return device->initialize(error) && device->connect();
}

Screen receive() {
    if (!attach(Path::usb)) {
        job.fail("USB unavailable");
        return Screen::failed;
    }
    firmware::usb::Upload receiver(image);
    uint8_t bytes[512];
    auto last = esp_timer_get_time();
    while (!job.cancel && connected()) {
        const auto n = xStreamBufferReceive(fifo, bytes, sizeof(bytes), pdMS_TO_TICKS(25));
        if (!n) {
            const int64_t timeout = screen == Screen::armed ? 120000000 : 5000000;
            if (esp_timer_get_time() - last > timeout) {
                job.fail("USB link timed out");
                return Screen::failed;
            }
            continue;
        }
        last = esp_timer_get_time();
        screen = Screen::receiving;
        const auto result = receiver.receive({bytes, n});
        if (!result.empty() && !device->write_vendor(result))
            break;
        if (receiver.problem()) {
            job.fail(receiver.problem());
            return Screen::failed;
        }
        if (receiver.pending())
            return Screen::review;
        if (!job.progress(firmware::received(), receiver.length()))
            break;
    }
    job.fail(overflow ? "USB overrun" : "Disconnected");
    return Screen::failed;
}

Screen shareDrive() {
    if (!drive::prepare())
        return Screen::failed;
    if (!attach(Path::drive)) {
        job.fail("Drive unavailable");
        return Screen::failed;
    }
    screen = Screen::armed;
    while (!job.cancel && !detached && medium != Medium::error) {
        if (medium == Medium::returned) {
            // Eject and detach can both return the medium. Never import on
            // cable loss, or while the host is still the owner.
            vTaskDelay(pdMS_TO_TICKS(80));
            if (detached || job.cancel || device->msc_owner(0) != Device::MscOwner::App)
                break;
            close();
            screen = Screen::reading;
            return drive::eject();
        }
        vTaskDelay(pdMS_TO_TICKS(25));
    }
    job.fail(detached ? "Disconnected" : "Drive not ready");
    return Screen::failed;
}
} // namespace

bool enabled(Path path) {
    return path != Path::lan && CONFIG_PUCK_USB_VID && productId(path) &&
           CONFIG_PUCK_USB_DRIVE_PID != CONFIG_PUCK_USB_TOOL_PID;
}

void open(Path path) {
    if (!enabled(path) || !enter(path, close))
        return;
    if (path == Path::drive)
        start(Screen::mounting, shareDrive);
    else
        start(Screen::armed, receive);
}

bool connected() {
    return !detached && !overflow;
}

void reply(bool installed) {
    if (device && device->write_vendor(firmware::usb::finishReply(installed)))
        vTaskDelay(pdMS_TO_TICKS(100));
}

void close() {
    device.reset();
    if (fifo) {
        vStreamBufferDelete(fifo);
        fifo = nullptr;
    }
}
} // namespace maintenance::link
