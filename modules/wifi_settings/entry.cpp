#include "entry.h"
#include <entry_file.h>

namespace wifi_settings {
namespace {
extern const char form[] asm("_binary_wifi_password_entry_template_json_start");
}

const char* resetEntry(const char* path, Settings* proposal) {
    if (proposal)
        proposal->clear();
    device_secret::Entry edit;
    if (auto* error = device_secret::resetEntry(path, form, maxFile, proposal ? &edit : nullptr))
        return error;
    return !proposal || edit.text.empty() ? nullptr : proposal->inspect(edit.text);
}
} // namespace wifi_settings
