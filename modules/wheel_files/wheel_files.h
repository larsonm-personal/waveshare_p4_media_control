#pragma once
#include <puck_abi.h>
#include <dial_defaults.h>
#include <nlohmann/json.hpp>
#include <map>
#include <array>
#include <cstdint>
#include <string>
#include <string_view>
#include <stdexcept>

namespace wheel_files {
using Json = nlohmann::json;
// Files are flat at the drive root, except for the independently editable pages.
// Webmin and flash still use the same combined pages object.
struct Pair {
    const char* key;
    const char* live;
    const char* example;
    const char* help;
    bool page() const { return std::string_view(live).rfind("pages/", 0) == 0; }
    bool menu() const { return std::string_view(live).rfind("pages/menu_", 0) == 0; }
    std::string source() const {
        std::string name(live);
        name.pop_back(); // Factory sources use .json, live files use .jsonc.
        return name;
    }
    void add(Json& sections, Json value) const;
    const Json& get(const Json& sections) const;
};

#include <puck_files.inc>
using Files = std::array<std::string, std::size(pairs)>;
inline constexpr size_t maxFile = 8192, maxRecord = 16384;

struct InvalidJson : std::runtime_error {
    const char* file;
    explicit InvalidJson(const char* name) : std::runtime_error(name), file(name) {}
};

// All public files describe one validated wheel. No disk or NVS dependencies.
// A file change set is inseparable from its validated document and base.
// No storage, private setup fields, credential access or write permission.
class Edit {
public:
    Edit(const Json& base, Json wheel);
    static Edit display(const Json& base, const Json& settings);
    bool matches(const Json& current) const { return current.dump() == previous; }
    bool reload() const { return (mask & PK_PUBLICATION_RELOAD) != 0; }
    const Json& value() const { return checked; }
    Json take() && { return std::move(checked); }
    const auto& files() const { return writes; }

private:
    explicit Edit(const Json& base) : previous(base.dump()), checked(base) {}
    std::string previous;
    Json checked;
    std::map<std::string, std::string> writes;
    uint32_t mask{};
};

Json split(Json wheel);
Files render(const Json& wheel, bool templates = false);
Json read(const Files& files);
Json withSection(const Json& wheel, std::string_view section, const std::string& input, uint64_t base = 0,
                 uint64_t expected = 0);
std::string changes(const Json& current, const Json& next, uint64_t base = 0, uint64_t expected = 0);
sim::DialDefaults dial(const Json& wheel);
} // namespace wheel_files
