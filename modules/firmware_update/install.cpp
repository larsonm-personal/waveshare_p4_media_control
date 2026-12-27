#include "install.h"
#include <ota.hpp>
#include <esp_image_format.h>
#include <esp_chip_info.h>
#include <psa/crypto.h>
#include <algorithm>
#include <cstring>
#include <cstdio>

#if !CONFIG_SECURE_SIGNED_ON_UPDATE || !CONFIG_BOOTLOADER_APP_ROLLBACK_ENABLE
#error "Enable signed application verification and automatic rollback for the update worker"
#endif

namespace firmware {
namespace {
struct Prefix {
    esp_image_header_t image;
    esp_image_segment_header_t segment;
    esp_app_desc_t app;
    Release release{};
};
static_assert(offsetof(Prefix, release) == 288);

enum class Stage { idle, reading, staged };
Stage stage = Stage::idle;
espp::Ota writer(espp::Ota::Config{});
Prefix header{};
Offer candidate{};
size_t count;
bool preview;
psa_hash_operation_t hash = PSA_HASH_OPERATION_INIT;
const char* problem = "";

Identity identity(const esp_app_desc_t& app, const Release& record) {
    Identity id{record};
    std::memcpy(id.version, app.version, sizeof(id.version) - 1);
    std::memcpy(id.sdk, app.idf_ver, sizeof(id.sdk) - 1);
    for (int i = 0; i < 6; ++i)
        std::snprintf(id.build + i * 2, 3, "%02x", app.app_elf_sha256[i]);
    return id;
}

bool fail(const char* why) {
    problem = why;
    abort();
    return false;
}

using Version = std::array<unsigned, 3>;
bool parseVersion(const char* text, Version& out) {
    char trailing;
    return std::sscanf(text, "%4u.%4u.%4u%c", &out[0], &out[1], &out[2], &trailing) == 3 &&
           std::strspn(text, "0123456789.") == std::strlen(text);
}

template <size_t N> bool plain(const char (&field)[N]) {
    for (unsigned char c : field) {
        if (c == 0)
            return true;
        if (c < ' ' || c > '~')
            return false;
    }
    return false;
}

bool inspect() {
    const auto& image = header.image;
    const auto& app = header.app;
    const auto& r = header.release;
    esp_chip_info_t chip{};
    esp_chip_info(&chip);
    if (image.magic != ESP_IMAGE_HEADER_MAGIC || image.chip_id != CONFIG_IDF_FIRMWARE_CHIP_ID ||
        chip.revision < image.min_chip_rev_full ||
        (image.max_chip_rev_full && chip.revision > image.max_chip_rev_full) ||
        app.magic_word != ESP_APP_DESC_MAGIC_WORD || header.segment.data_len < sizeof(app) + sizeof(r))
        return fail("Incompatible app");
    if (r.magic != magic || r.format != 1 || r.size != sizeof(r) || !plain(app.project_name) ||
        !plain(app.version) || !plain(app.idf_ver) || !plain(r.board) || !plain(r.profile) ||
        !plain(r.channel) || !plain(r.built) || !plain(r.summary) || !r.built[0])
        return fail("Invalid release record");
    const auto& current = *esp_app_get_description();
    if (std::strcmp(app.project_name, current.project_name) || std::strcmp(r.profile, release.profile) ||
        std::strcmp(r.channel, release.channel))
        return fail("Wrong firmware profile");
    if (std::strcmp(r.board, release.board))
        return fail("Wrong board");
    if (r.layout != release.layout || r.firstSettings > release.lastSettings ||
        r.lastSettings < release.lastSettings)
        return fail("Incompatible layout");
    if (!std::memcmp(current.app_elf_sha256, app.app_elf_sha256, 32))
        return fail("Already installed");
    Version from{}, to{};
    if (!parseVersion(current.version, from) || !parseVersion(app.version, to))
        return fail("Invalid version");
    candidate.kind = to < from ? "Downgrade" : to == from ? "Rebuild" : "Update";
    candidate.image = identity(app, r);
    return true;
}
} // namespace

Identity running() {
    return identity(*esp_app_get_description(), release);
}
const char* runningSlot() {
    return esp_ota_get_running_partition()->label;
}
bool pending() {
    return writer.is_pending_verify();
}
bool confirm() {
    std::error_code ec;
    return writer.mark_app_valid(ec);
}
const char* error() {
    return problem;
}
size_t received() {
    return count;
}

void abort() {
    std::error_code ec;
    writer.abort(ec);
    psa_hash_abort(&hash);
    stage = Stage::idle;
}

bool begin(size_t length, bool reviewOnly) {
    if (stage != Stage::idle || pending()) {
        problem = "Busy";
        return false;
    }
    problem = "";
    count = 0;
    candidate = {};
    candidate.length = length;
    preview = reviewOnly;
    if (length < sizeof(header) || length > writer.update_partition_size())
        return fail("Invalid size");
    if (psa_crypto_init() != PSA_SUCCESS || psa_hash_setup(&hash, PSA_ALG_SHA_256) != PSA_SUCCESS)
        return fail("Hash unavailable");
    stage = Stage::reading;
    return true;
}

bool write(Bytes data) {
    if (stage != Stage::reading || data.size() > candidate.length - count)
        return fail("Length mismatch");
    if (psa_hash_update(&hash, data.data(), data.size()) != PSA_SUCCESS)
        return fail("Hash failed");
    std::error_code ec;
    const auto total = count + data.size();
    if (count < sizeof(header)) {
        const auto n = std::min(data.size(), sizeof(header) - count);
        auto* bytes = reinterpret_cast<uint8_t*>(&header);
        std::memcpy(bytes + count, data.data(), n);
        data = data.subspan(n);
        if (total >= sizeof(header)) {
            if (!inspect())
                return false;
            if (!preview &&
                (!writer.begin(candidate.length, ec) || !writer.write({bytes, sizeof(header)}, ec)))
                return fail("Cannot start update");
        }
    }
    if (!preview && !data.empty() && !writer.write(data, ec))
        return fail("Flash write failed");
    count = total;
    return true;
}

bool complete(Offer& offer) {
    if (stage != Stage::reading || count != candidate.length || (!preview && count != writer.bytes_written()))
        return fail("Length mismatch");
    size_t n;
    if (psa_hash_finish(&hash, candidate.digest.data(), candidate.digest.size(), &n) != PSA_SUCCESS ||
        n != candidate.digest.size())
        return fail("Hash failed");
    offer = candidate;
    stage = preview ? Stage::idle : Stage::staged;
    return true;
}

bool install(const Offer& approved) {
    if (stage != Stage::staged || approved.length != count || approved.digest != candidate.digest)
        return fail("File changed");
    std::error_code ec;
    // espp 1.6 validates AND changes the next boot slot in this call.
    if (!writer.finish(ec))
        return fail("Verification failed");
    stage = Stage::idle;
    return true;
}
} // namespace firmware
