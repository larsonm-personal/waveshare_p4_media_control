#pragma once
#include <face.h>
#include <puck_transport.hpp>
#include <memory>

namespace puck::ui {
class TouchSurface;

// One immutable drawing revision. The owner serializes publication with
// rendering. Only fitting and local paint require the display lock.
class Presenter {
public:
    explicit Presenter(puck::abi::Session& owner);
    ~Presenter();
    Presenter(const Presenter&) = delete;
    Presenter& operator=(const Presenter&) = delete;
    bool record(const puck::Face&, TouchSurface* surface = nullptr);
    void controls(const puck::Face&, TouchSurface& surface);
    void invalidate(puck::FaceView&) const;
    void draw(lv_layer_t* layer, int left, int top) const;
    // While the publication owner is held, the fitted panel is read-only
    // even during a draw. Only a distinct projection needs the LVGL lock.
    bool reuseViewer() const;
    void prepareViewer() const;
#ifndef ESP_PLATFORM
    void drawViewer(lv_layer_t* layer, int left, int top) const;
#endif
    void replay(Drawing& drawing) const;
    uint64_t serial() const;
    struct Profile {
        size_t source{}, panel{}, web{}, bounds{}, fitted{}, reserved{};
        unsigned fits{}, visits{}, painted{}, panels{}, viewers{};
    };
    Profile usage() const;
    // Opt-in in-memory comparison against unculled replay.
    void instrument(bool cull);

private:
    struct Impl;
    std::unique_ptr<Impl> state;
};
} // namespace puck::ui
