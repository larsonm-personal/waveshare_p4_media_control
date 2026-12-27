#include "entry_file.h"
#include <mbedtls/platform_util.h>
#include <cerrno>
#include <cstdio>

namespace device_secret {
Entry::~Entry() {
    if (!text.empty())
        mbedtls_platform_zeroize(text.data(), text.size());
}

const char* resetEntry(const char* path, std::string_view form, size_t limit, Entry* edit) {
    Entry ignored;
    auto& text = (edit ? *edit : ignored).text;
    const char* error = nullptr;
    if (auto* file = std::fopen(path, "rb")) {
        text.resize(limit + 1);
        const auto n = std::fread(text.data(), 1, text.size(), file);
        const bool failed = std::ferror(file);
        if (std::fclose(file) || failed)
            return "Cannot read entry file";
        text.resize(n);
        if (text == form) {
            text.clear();
            return nullptr;
        }
        if (edit && n > limit)
            error = limit == 1024 ? "Settings over 1 KiB" : "Entry file too large";
        if (edit && !n)
            error = "Empty entry file";
    } else if (errno != ENOENT)
        return "Cannot open entry file";

    auto* file = std::fopen(path, "wb");
    if (!file)
        return "Cannot restore template";
    const bool ok = std::fwrite(form.data(), 1, form.size(), file) == form.size();
    if (std::fclose(file) || !ok)
        return "Cannot restore template";
    return error;
}
} // namespace device_secret
