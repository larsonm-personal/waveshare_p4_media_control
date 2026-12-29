#pragma once
#include <cstddef>
#include <cstdint>
#include <string_view>

// The diagnostic implementation is linked only into a requested ESP-EMU
// test image. No per-event console writes, dynamic strings or room data.
namespace live_room::timing {
#ifdef PUCK_TIMING
uint32_t clockUs();
void record(const char* name, uint32_t start, uint32_t elapsed, uint32_t detail);
inline void mark(const char* name, uint32_t detail = 0) {
    record(name, clockUs(), 0, detail);
}
class Span {
public:
    explicit Span(const char* key) : name(key), start(clockUs()) {}
    void acquired() {
        wait = clockUs() - start;
        start += wait;
    }
    void finish() {
        if (name)
            record(name, start, clockUs() - start, wait);
        name = nullptr;
    }
    ~Span() { finish(); }

private:
    const char* name;
    uint32_t start, wait{};
};
enum class Art { Normal, Ahead, Extra, Wide, Pressure, Partial };
void nextArt(std::string_view mode);
Art art();
void watchTask();
void packet(const void* buffer, size_t size);
void drain();
#else
inline void mark(const char*, uint32_t = 0) {}
struct Span {
    explicit Span(const char*) {}
    static void acquired() {}
    static void finish() {}
    ~Span() {}
};
#endif
} // namespace live_room::timing
