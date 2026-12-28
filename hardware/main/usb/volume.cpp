#include "storage/layout.h"
#include "volume.h"
#include <esp_vfs_fat.h>
#include <esp_partition.h>
#include <diskio_wl.h>
#include <algorithm>
#include <iterator>

namespace maintenance::drive {
std::string fatPath(wl_handle_t drive, const char* name) {
    return std::to_string(ff_diskio_get_pdrv_wl(drive)) + ":/" + name;
}

Volume::~Volume() {
    if (file)
        fclose(file);
    if (handle != WL_INVALID_HANDLE)
        esp_vfs_fat_spiflash_unmount_rw_wl(root, handle);
}

bool Volume::mount(bool provision) {
    // Match the label lookup used by the IDF mount on every handoff.
    const auto* p =
        esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_ANY, partitionLabel);
    if (!p || p->subtype != ESP_PARTITION_SUBTYPE_DATA_FAT || p->address != puck::flash::drive ||
        p->size != puck::flash::volume)
        return false;

    esp_vfs_fat_mount_config_t cfg{};
    cfg.max_files = 3;
    cfg.allocation_unit_size = 4096;
    if (provision) {
        // Only provision a completely erased volume before sharing it.
        uint8_t block[4096];
        cfg.format_if_mount_failed = true;
        for (size_t i = 0; i < p->size; i += sizeof(block)) {
            if (esp_partition_read(p, i, block, sizeof(block)) != ESP_OK)
                return false;
            if (!std::all_of(std::begin(block), std::end(block), [](auto b) { return b == 0xff; })) {
                cfg.format_if_mount_failed = false;
                break;
            }
        }
    }

    wl_handle_t mounted = WL_INVALID_HANDLE;
    if (esp_vfs_fat_spiflash_mount_rw_wl(root, partitionLabel, &cfg, &mounted) != ESP_OK) {
        // FatFs can reject the filesystem after IDF has opened wear levelling.
        // There is no VFS mount to unmount in that case.
        if (mounted != WL_INVALID_HANDLE)
            wl_unmount(mounted);
        return false;
    }
    handle = mounted;
    return true;
}

} // namespace maintenance::drive
