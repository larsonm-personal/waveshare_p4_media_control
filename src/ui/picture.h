#pragma once
#include "pages.h"
#include "touch_surface.h"
#include <puck_paint.inc>
#include <cstring>

namespace puck::ui::picture {
namespace make = puck::abi::paint;

struct Storage {
    std::vector<PkOp> ops;
    std::vector<uint8_t> text;
    std::vector<PkPoint> points;
    std::vector<PkInfo> info;
    bool same(const Storage& other) const;
    size_t used() const;
    size_t reserved() const;
    PkProjection request(uint64_t serial, uint32_t surface) const;
    void project(puck::abi::Session& session, const PkProjection&);
};

// Null storage requests current controls only. Neither pass paints.
void plan(puck::abi::Session&, const puck::Face&, Storage*, TouchSurface*);

} // namespace puck::ui::picture
