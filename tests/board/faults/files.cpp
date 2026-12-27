#include "clients/host.h"
#include "usb/volume.h"
#include <cstdio>
#include <string_view>

namespace ota_trial {
void File::selectFile(const char* command) {
    problem = nullptr;
    pcReply.clear();
    size = declared = 0;
    fault = Fault::none;
    char name[12]{};
    if (std::sscanf(command, "%zu %zu %11s", &size, &declared, name) != 3) {
        size = 0;
        return;
    }
    static constexpr struct {
        std::string_view name;
        Fault fault{};
    } conditions[] = {
        {"lost", Fault::lostReply},
        {"offline", Fault::offline},
        {"origin", Fault::foreignOrigin},
        {"nogrant", Fault::noGrant},
        {"nosession", Fault::noSession},
        {"replay", Fault::replay},
        {"finish", Fault::lostFinish},
        {"packet", Fault::packet},
        {"extra", Fault::extraFile},
        {"full", Fault::fullDrive},
        {"changed", Fault::changedFile},
        {"readonly", Fault::readOnly},
        {"templates", Fault::damagedTemplates},
    };
    for (const auto& condition : conditions)
        if (condition.name == name)
            fault = condition.fault;
}

// Model a bad sector between the preview and approved reads. The real
// filesystem and installer have no knowledge of this fault.
bool changeSector() {
    maintenance::drive::Volume drive;
    if (!drive.mount())
        return false;
    drive.file = std::fopen("/drive/UPDATE.BIN", "r+b");
    if (!drive.file || std::fseek(drive.file, 4096, SEEK_SET))
        return false;
    const int byte = std::fgetc(drive.file);
    return byte != EOF && !std::fseek(drive.file, 4096, SEEK_SET) &&
           std::fputc(byte ^ 1, drive.file) != EOF && std::fflush(drive.file) == 0;
}
} // namespace ota_trial
