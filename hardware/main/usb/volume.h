#pragma once
#include <wear_levelling.h>
#include <cstdio>

namespace maintenance::drive {
inline constexpr char root[] = "/drive";
inline constexpr char entry[] = "/drive/wifi_password_entry.json";

// Mounted only while the application owns the volume. Destroy the mount
// before exposing the same partition through the USB mass storage driver.
struct Volume {
    Volume() = default;
    Volume(const Volume&) = delete;
    Volume& operator=(const Volume&) = delete;

    wl_handle_t handle = WL_INVALID_HANDLE;
    FILE* file{};

    ~Volume();
    bool mount(bool provision = false);
};
} // namespace maintenance::drive
