#pragma once
#include <cstdint>
#include <cstddef>
#include <new>
#include <vector>
#ifndef PUCK_TEST
#include <ArduinoJson.h>
#include "esphome/core/hal.h"
#endif

namespace puck_ir {
struct Frame {
    int32_t seq;
    uint32_t tick;
    uint16_t start, length;
    bool similar;
};

// All calls run on ESPHome's main loop. No storage writes or allocation on RX.
struct Ring {
    static constexpr int slots = 128, words = 7168;
    Frame frames[slots]{};
    int32_t data[words]{};
    int head = 0, count = 0, write_at = 0, used = 0;
    int32_t last = 0;
    uint32_t boot = 0, dropped = 0, evicted = 0;
    const Frame& at(int i) const { return frames[(head + i) % slots]; }
    int32_t sample(const Frame& f, int i) const { return data[(f.start + i) % words]; }
    const Frame* get(int32_t seq) const {
        if (seq <= 0 || seq > last || last - seq >= count)
            return nullptr;
        return &at(count - 1 - (last - seq));
    }
    void clear() { head = count = write_at = used = 0; }
    static bool near(int32_t a, int32_t b) {
        int64_t diff = int64_t(a) - b;
        int64_t tol = 80 + (b < 0 ? -int64_t(b) : int64_t(b)) / 5;
        return diff >= -tol && diff <= tol;
    }
    void push(const std::vector<int32_t>& x, uint32_t now) {
        if (x.empty() || x.size() > words || last == INT32_MAX) {
            ++dropped;
            return;
        }
        int n = int(x.size());
        bool similar = false;
        if (count) {
            auto& p = at(count - 1);
            similar = (now - p.tick <= 300 && n == p.length);
            for (int i = 0; similar && i < n; ++i)
                similar = near(x[i], sample(p, i));
        }
        while (count == slots || used + n > words) {
            used -= at(0).length;
            head = (head + 1) % slots;
            --count;
            ++evicted;
        }
        frames[(head + count) % slots] = {++last, now, uint16_t(write_at), uint16_t(n), similar};
        for (auto v : x) {
            data[write_at] = v;
            write_at = (write_at + 1) % words;
        }
        ++count;
        used += n;
    }
    // Recognize an ordinary NEC frame, including extended addresses.
    bool nec(const Frame& f, uint32_t& bits) const {
        if (f.length < 67 || !near(sample(f, 0), 9000) || !near(sample(f, 1), -4500))
            return false;
        bits = 0;
        for (int i = 0; i < 32; i++) {
            if (!near(sample(f, 2 + 2 * i), 560))
                return false;
            int v = sample(f, 3 + 2 * i);
            if (near(v, -1690))
                bits |= uint32_t(1) << i;
            else if (!near(v, -560))
                return false;
        }
        return near(sample(f, 66), 560) && (((bits >> 16) ^ (bits >> 24)) & 255) == 255;
    }
};
static_assert(sizeof(Ring) <= 32768);
inline Ring* history = nullptr;
inline void init(uint32_t boot) {
    if (!history) {
        history = new (std::nothrow) Ring();
        if (history)
            history->boot = boot & 0x7fffffffU;
    }
}

#ifndef PUCK_TEST
inline void metadata(JsonObject root, const Frame& f) {
    root["id"] = f.seq;
    root["age_ms"] = uint32_t(esphome::millis() - f.tick);
    root["length"] = f.length;
    root["similar"] = f.similar;
    uint32_t bits;
    if (history->nec(f, bits)) {
        root["protocol"] = "NEC";
        root["address"] = ((bits ^ (bits >> 8)) & 255) == 255 ? bits & 255 : bits & 65535;
        root["command"] = (bits >> 16) & 255;
    }
}
inline bool status(JsonObject root) {
    if (!history) {
        root["error"] = "no_memory";
        return false;
    }
    root["boot"] = history->boot;
    root["count"] = history->count;
    root["oldest"] = history->count ? history->at(0).seq : 0;
    root["last_id"] = history->last;
    root["evicted"] = history->evicted;
    root["dropped"] = history->dropped;
    return true;
}
inline void list(JsonObject root, int after, int limit, bool recent) {
    if (!status(root))
        return;
    if (limit < 1 || limit > 8 || after < 0) {
        root["error"] = "invalid_range";
        return;
    }
    auto items = root["items"].to<JsonArray>();
    int i = recent && history->count > limit ? history->count - limit : 0;
    for (; i < history->count; i++) {
        auto& f = history->at(i);
        if (f.seq <= after)
            continue;
        if (int(items.size()) == limit)
            break;
        metadata(items.add<JsonObject>(), f);
    }
    root["more"] = i < history->count;
}
inline void read_frame(JsonObject root, int seq, int offset) {
    if (!status(root))
        return;
    const Frame* p = history->get(seq);
    if (!p) {
        root["error"] = "not_found";
        return;
    }
    if (offset < 0 || offset >= p->length) {
        root["error"] = "invalid_offset";
        return;
    }
    metadata(root, *p);
    auto a = root["timings_us"].to<JsonArray>();
    int i = offset;
    for (; i < p->length && i < offset + 96; i++)
        a.add(history->sample(*p, i));
    root["next_offset"] = i == p->length ? -1 : i;
}
#endif
} // namespace puck_ir
