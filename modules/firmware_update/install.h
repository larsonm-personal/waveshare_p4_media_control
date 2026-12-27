#pragma once
#include <array>
#include <span>
#include <cstdint>
#include <cstddef>

namespace firmware {
// Stored immediately after esp_app_desc_t. Fixed fields keep PC inspection simple.
struct Release {
    uint32_t magic;
    uint16_t format, size;
    uint16_t layout, firstSettings, lastSettings, reserved;
    char board[32], profile[16], channel[12], built[24], summary[60];
};
static_assert(sizeof(Release) == 160);
constexpr uint32_t magic = 0x314b4350; // PCK1
// Application-supplied record lives in .rodata_custom_desc in the signed app.
extern const Release release;

struct Identity {
    Release record{};
    char version[32]{};
    char sdk[32]{};
    char build[13]{}; // Display only. Comparison uses all 32 bytes of the ELF hash.
};
using Digest = std::array<uint8_t, 32>;
struct Offer {
    Identity image;
    size_t length{};
    Digest digest{};
    const char* kind = "Update";
};

Identity running();
const char* runningSlot();
bool pending();
bool confirm();

// One owner calls these in order. A review-only pass reads a local file
// without touching flash. Streaming adapters stage directly in the other slot.
using Bytes = std::span<const uint8_t>;
bool begin(size_t length, bool reviewOnly = false);
bool write(Bytes data);
bool complete(Offer& offer);
bool install(const Offer& approved);
void abort();
const char* error();
size_t received();
} // namespace firmware
