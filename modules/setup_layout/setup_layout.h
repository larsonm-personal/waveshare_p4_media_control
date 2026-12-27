#pragma once
#include <nlohmann/json_fwd.hpp>
#include <array>
#include <cstddef>
#include <stdexcept>
#include <string>

namespace setup_layout {
enum Action { Lan, Usb, Drive, Back, Cancel, Details, Approve, Room, Share, Control };

struct Button {
    Action action;
    const char* key;
    const char* label;
    int x, y, width, height;
};

struct Page {
    const char* name;
    const char* live;
    const char* example;
    int top, bottom;
    size_t count;
    Button buttons[4];
    const Button* begin() const { return buttons; }
    const Button* end() const { return buttons + count; }
};
} // namespace setup_layout

#include <setup_defaults.h>

namespace setup_layout {
struct InvalidPage : std::runtime_error {
    const char* file;
    explicit InvalidPage(const char* path) : std::runtime_error(path), file(path) {}
};

// Edit a candidate copy. Validate the set after reading all pages, since Back
// and Install can move together across two different screens.
std::string render(const Page& page, bool locked);
void read(Page& page, const std::string& text);
void validate(const Layout& pages);
bool same(const Page& a, const Page& b);

// Store only changed pages in the wheel record. Setup actions are never dial bindings.
void store(nlohmann::json& wheel, const Layout& pages);
void restore(const nlohmann::json& wheel, Layout& pages);
} // namespace setup_layout
