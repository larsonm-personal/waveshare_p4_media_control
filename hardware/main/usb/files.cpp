#include "files.h"
#include "volume.h"
#include <ff.h>

namespace maintenance::drive {
bool readText(const std::string& path, std::string& text, size_t limit) {
    FIL file{}; // FatFs allocates its sector buffer on first use.
    if (f_open(&file, path.c_str(), FA_READ) != FR_OK)
        return false;
    bool ok = f_size(&file) <= limit;
    if (ok) {
        text.resize(f_size(&file));
        UINT n = 0;
        ok = f_read(&file, text.data(), text.size(), &n) == FR_OK && n == text.size();
    }
    return f_close(&file) == FR_OK && ok;
}

static bool writeText(const std::string& path, std::string_view text) {
    FIL file{}; // FatFs allocates its sector buffer on first use.
    if (f_open(&file, path.c_str(), FA_WRITE | FA_CREATE_ALWAYS) != FR_OK)
        return false;
    UINT n = 0;
    auto result = f_write(&file, text.data(), text.size(), &n);
    return f_close(&file) == FR_OK && result == FR_OK && n == text.size();
}

// Also repair missing, truncated or modified templates on each handoff.
// A PC copying a template might carry the read-only bit onto a live file.
bool refresh(const std::string& path, std::string_view text, bool locked) {
    FILINFO info{};
    auto result = f_stat(path.c_str(), &info);
    if (result != FR_OK && result != FR_NO_FILE)
        return false;
    std::string saved;
    const bool same =
        result == FR_OK && info.fsize == text.size() && readText(path, saved, text.size()) && saved == text;
    bool readOnly = (info.fattrib & AM_RDO) != 0;
    if (same && locked == readOnly)
        return true;
    if (readOnly && f_chmod(path.c_str(), 0, AM_RDO) != FR_OK)
        return false;
    if (!same && !writeText(path, text))
        return false;
    if (locked && f_chmod(path.c_str(), AM_RDO, AM_RDO) != FR_OK)
        return false;
    return readText(path, saved, text.size()) && saved == text && f_stat(path.c_str(), &info) == FR_OK &&
           bool(info.fattrib & AM_RDO) == locked;
}

// A copied file can carry the read-only attribute. Leave an already writable
// directory entry alone and let resetEntry create a missing form.
bool makeWritable(wl_handle_t drive, const char* name) {
    const auto path = fatPath(drive, name);
    FILINFO info{};
    const auto result = f_stat(path.c_str(), &info);
    if (result != FR_OK)
        return result == FR_NO_FILE;
    return !(info.fattrib & AM_RDO) || f_chmod(path.c_str(), 0, AM_RDO) == FR_OK;
}
} // namespace maintenance::drive
