#pragma once
// Test-only policies. The opening display owner samples the trial once.
// All work stays synchronous under the same display lock as the real cache.
#include "room/timing.h"
#include <array>
#include <cmath>
#include <cstdlib>

namespace live_room::timing {
struct CacheTrial {
    Art mode{art()};
    const int count = mode == Art::Extra ? 6 : 5;
    static constexpr int capacity = 6;
    const int width = mode == Art::Wide ? 560 : 466;
    int lastLeft = 0, lastTop = 0;
    float lastScale = 0;
    std::array<bool, capacity> prepared{};

    ~CacheTrial() {
        for (bool unused : prepared)
            if (unused)
                mark("waste");
        mark("closed");
    }
    void reuse(int slot, bool hit, bool speculative) {
        if (prepared[slot] && (!hit || !speculative)) {
            mark(hit ? "used" : "waste");
            prepared[slot] = false;
        }
        if (!hit && speculative)
            prepared[slot] = true;
    }
    template <class Fill> void ahead(int left, int top, float scale, int offset, int rows, Fill&& fill) {
        // The interval is the full viewport, not just this refresh band. The
        // spare slot must be outside the modulo range of every visible row.
        const auto start = int(std::floor(double(-offset) / rows));
        const auto end = int(std::floor(double(465 - offset) / rows));
        if ((mode == Art::Ahead || mode == Art::Extra) && lastLeft == left && lastScale == scale &&
            lastTop != top && end - start + 1 < count) {
            const int target = top < lastTop ? end + 1 : start - 1;
            for (int i = start; i <= end; ++i)
                if ((target - i) % count == 0)
                    std::abort();
            fill(target, true);
        }
        lastLeft = left;
        lastTop = top;
        lastScale = scale;
    }
};
} // namespace live_room::timing
