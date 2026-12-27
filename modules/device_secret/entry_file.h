#pragma once
#include <string>
#include <string_view>

namespace device_secret {
// A one-use USB edit. Never serialize it to the monitor or to a settings file.
struct Entry {
    Entry() = default;
    Entry(const Entry&) = delete;
    ~Entry();
    std::string text;
};

// At handoff discard interrupted edits. On eject supply an Entry to capture
// an edit in RAM. In both cases restore the blank form before validation.
const char* resetEntry(const char* path, std::string_view form, size_t limit, Entry* edit = nullptr);
} // namespace device_secret
