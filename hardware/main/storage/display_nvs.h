#pragma once
#include <display_store.h>

namespace trial {
struct DisplayNvs final : puck::DisplayStore {
    bool load(puck::Settings& settings) override;
    bool save(const puck::Settings& settings) override;
    bool clear() override;
};
} // namespace trial
