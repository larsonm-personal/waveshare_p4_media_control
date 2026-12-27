#pragma once
#include "display_store.h"
#include <optional>

namespace dial_test {
// Stand-in for the board's flash in the native UI reference.
struct MemoryDisplay final : puck::DisplayStore {
    bool writable = true;
    std::optional<puck::Settings> record;

    bool load(puck::Settings& settings) override {
        if (record)
            settings = *record;
        return true;
    }
    bool save(const puck::Settings& settings) override {
        if (writable)
            record = settings;
        return writable;
    }
    bool clear() override {
        if (writable)
            record.reset();
        return writable;
    }
};
} // namespace dial_test
