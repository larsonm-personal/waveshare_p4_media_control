#include "media_sdk.h"
#include <esp_partition.h>
#include <esp_vfs_fat.h>
#include <diskio_wl.h>
#include <ff.h>

bool media_fat_verify(const void* part, size_t address) {
    const esp_partition_t* p = part;
    return p->subtype == ESP_PARTITION_SUBTYPE_DATA_FAT && p->address == address;
}
int32_t media_fat_mount(bool format) {
    esp_vfs_fat_mount_config_t cfg = {
        .max_files = 3, .allocation_unit_size = 4096, .format_if_mount_failed = format};
    wl_handle_t handle = WL_INVALID_HANDLE;
    if (esp_vfs_fat_spiflash_mount_rw_wl("/drive", "update", &cfg, &handle) != ESP_OK) {
        if (handle != WL_INVALID_HANDLE)
            wl_unmount(handle);
        return -1;
    }
    return handle;
}
void media_fat_unmount(int32_t drive) {
    esp_vfs_fat_spiflash_unmount_rw_wl("/drive", drive);
}
int32_t media_fat_stat(const char* path, size_t* size) {
    FILINFO file;
    FRESULT rc = f_stat(path, &file);
    if (rc == FR_NO_FILE)
        return -2;
    if (rc != FR_OK)
        return -1;
    *size = file.fsize;
    return ((file.fattrib & AM_DIR) ? 1 : 0) | ((file.fattrib & AM_RDO) ? 2 : 0);
}
size_t media_fat_free(const char* path, size_t* cluster) {
    FATFS* fs = NULL;
    DWORD free = 0;
    if (f_getfree(path, &free, &fs) != FR_OK)
        return 0;
    *cluster = fs->csize * FF_MAX_SS;
    return free;
}
bool media_fat_lock(const char* path, bool locked) {
    return f_chmod(path, locked ? AM_RDO : 0, AM_RDO) == FR_OK;
}
