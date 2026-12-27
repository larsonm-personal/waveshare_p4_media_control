#pragma once
#include "faults/files.h"
#include <install.h>
#include <string>

namespace firmware::usb {
class Upload;
}
namespace ota_trial {
enum class DriveFile { app, wifi, settings };
// The virtual PC alone knows what it selected, declared and received.
struct File {
    size_t size{}, declared{};
    Fault fault{};
    DriveFile file{};
    bool cable{}, preview{};
    std::string changed, pcReply;
    const char* problem{};
    void selectFile(const char* command);
    bool fail(const char* text);
};
extern File pc;
bool openHost(File& requestFile);
firmware::Bytes readHost(size_t offset, size_t length);
void closeHost();
bool copyDrive(File& requestFile);
bool uploadUsb(File& requestFile, firmware::usb::Upload& connection);
void usbResult(const File& requestFile, firmware::Bytes bytes, bool accepted);
bool uploadCable();
void cableReply(firmware::Bytes bytes);
} // namespace ota_trial
