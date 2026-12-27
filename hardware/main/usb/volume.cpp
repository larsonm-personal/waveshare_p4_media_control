#include "volume.h"
#include <esp_vfs_fat.h>
#include <esp_partition.h>
#include <algorithm>
#include <iterator>

namespace maintenance::drive {
Volume::~Volume() {
    if (file)
        fclose(file);
    if (handle != WL_INVALID_HANDLE)
        esp_vfs_fat_spiflash_unmount_rw_wl(root, handle);
}
bool Volume::mount(bool provision) {
    esp_vfs_fat_mount_config_t cfg{};
    cfg.max_files = 3;
    cfg.allocation_unit_size = 4096;
    if (provision) {
        auto* p = esp_partition_find_first(ESP_PARTITION_TYPE_DATA, ESP_PARTITION_SUBTYPE_DATA_FAT, "update");
        uint8_t block[4096];
        // Only provision the blank, dedicated volume in the current layout.
        if (!p || p->address != 0x820000 || p->size != 8 * 1024 * 1024)
            return false;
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
    return esp_vfs_fat_spiflash_mount_rw_wl(root, "update", &cfg, &handle) == ESP_OK;
}

} // namespace maintenance::drive
