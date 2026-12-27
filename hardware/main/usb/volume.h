#pragma once
#include <wear_levelling.h>
#include <cstdio>
#include <string>

namespace maintenance::drive {
inline constexpr char partitionLabel[] = "update";
inline constexpr char root[] = "/drive";
inline constexpr char wifiFile[] = "wifi_password_entry.json";

// FatFs uses a drive number for file attributes, independently of the VFS mount point.
std::string fatPath(wl_handle_t drive, const char* name);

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
