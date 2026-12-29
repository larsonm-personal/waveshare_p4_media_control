#pragma once
#include "touch.h"
#include "paint.h"
#include <puck_transport.hpp>
#include <functional>

namespace puck::ui {
// Borrowed for one projection. Only the raster callback can be retained.
using DrawHandset = std::function<void(lv_layer_t*, int, int, float)>;
struct OverlayFacts {
    PkView view{};
    uint32_t slot{}, serial{};
    std::array<bool, handsetRoles.size()> installed{};
    std::string_view title, feedback;
    char scale[16]{};
    const std::vector<Point>* outline{};
};
struct Overlay {
    // After input or a state change, mark only the parts that need painting.
    virtual void invalidate(lv_obj_t* widget) { lv_obj_invalidate(widget); }
    virtual OverlayFacts facts() const = 0;
    virtual const DrawHandset& drawing() const = 0;
    virtual int imageWidth() const = 0;
    virtual void pointer(lv_event_code_t code, int x, int y) = 0;

protected:
    ~Overlay() = default;
};

// The layout check and offline tools can interrogate the same target map
// without a display, asset cache, room controller or equipment connection.
class PageProbe {
public:
    explicit PageProbe(const Face& f);
    ~PageProbe();
    Key at(int x, int y) const;

private:
    struct State;
    std::unique_ptr<State> state;
};

const char* buildLabel();
} // namespace puck::ui
