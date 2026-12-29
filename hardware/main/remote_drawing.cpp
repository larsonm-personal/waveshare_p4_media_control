#include "remote_drawing.h"
#include "room/timing.h"
#ifdef PUCK_TIMING
#include "../../tests/migration/cache_trial.h"
#endif
#include <remote_store.h>
#include <esp_heap_caps.h>
#include <array>
#include <cmath>
#include <memory>
#include <optional>
#include <stdexcept>

namespace live_room {
namespace {
// LVGL retains SVG text nodes, but its text painter needs FreeType. Use the
// dial fonts for the centered, single-line legends in the handset library.
struct Legend {
    float x = 0, y = 0, size = 16;
    std::string text;
};

void legends(const lv_svg_node_t* node, std::vector<Legend>& out) {
    if (node->type == LV_SVG_TAG_TEXT) {
        Legend item;
        for (uint32_t i = 0; i < lv_array_size(&node->attrs); ++i) {
            const auto* a = static_cast<const lv_svg_attr_t*>(lv_array_at(&node->attrs, i));
            if (a->val_type != LV_SVG_ATTR_VALUE_DATA)
                continue;
            if (a->id == LV_SVG_ATTR_X)
                item.x = a->value.fval;
            if (a->id == LV_SVG_ATTR_Y)
                item.y = a->value.fval;
            if (a->id == LV_SVG_ATTR_FONT_SIZE)
                item.size = a->value.fval;
        }
        for (uint32_t i = 0; i < node->base.child_cnt; ++i) {
            auto* child = LV_SVG_NODE_CHILD(node, i);
            if (child->type == LV_SVG_TAG_CONTENT && child->xml_id)
                item.text += child->xml_id;
        }
        if (!item.text.empty())
            out.push_back(std::move(item));
    }
    for (uint32_t i = 0; i < node->base.child_cnt; ++i)
        legends(LV_SVG_NODE_CHILD(node, i), out);
}

const lv_font_t& font(float size) {
    if (size >= 36)
        return lv_font_montserrat_36;
    if (size >= 32)
        return lv_font_montserrat_32;
    if (size >= 28)
        return lv_font_montserrat_28;
    if (size >= 24)
        return lv_font_montserrat_24;
    if (size >= 22)
        return lv_font_montserrat_22;
    if (size >= 20)
        return lv_font_montserrat_20;
    if (size >= 18)
        return lv_font_montserrat_18;
    if (size >= 16)
        return lv_font_montserrat_16;
    return lv_font_montserrat_14;
}

struct Drawing {
    std::unique_ptr<lv_svg_render_obj_t, decltype(&lv_svg_render_delete)> shapes{nullptr,
                                                                                 lv_svg_render_delete};
    std::vector<Legend> labels;

    // One 466 px viewport spans at most five 128-row strips, even mid-scroll.
    // Only the artwork and legends belong here. The dial draws its overlays last.
    static constexpr int viewport = puck::ui::diameter;
    static constexpr int rows = 128;
    static_assert(viewport <= (5 - 1) * rows);
#ifdef PUCK_TIMING
    timing::CacheTrial trial;
    const int width = trial.width, count = trial.count;
    static constexpr int capacity = timing::CacheTrial::capacity;
#else
    static constexpr int width = viewport, count = 5, capacity = count;
#endif

    struct Strip {
        std::unique_ptr<lv_obj_t, decltype(&lv_obj_delete)> canvas{nullptr, lv_obj_delete};
        int left = 0, top = 0;
        float scale = 0;
    };
    std::unique_ptr<uint8_t, decltype(&heap_caps_free)> pixels{nullptr, heap_caps_free};
    std::array<Strip, capacity> strips;
    std::optional<int> origin;

    void prepareCache() {
        const size_t bytes = rows * lv_draw_buf_width_to_stride(width, LV_COLOR_FORMAT_RGB565);
        // LVGL needs an extra ARGB8888 surface while painting one RGB565 strip.
        auto available = heap_caps_get_largest_free_block(MALLOC_CAP_SPIRAM);
        timing::mark("largest", available);
#ifdef PUCK_TIMING
        if (trial.mode == timing::Art::Pressure)
            available = 0;
#endif
        if (available < (count + 2) * bytes + LV_DRAW_BUF_ALIGN)
            return;
        pixels.reset(static_cast<uint8_t*>(heap_caps_malloc(count * bytes, MALLOC_CAP_SPIRAM)));
        if (!pixels)
            return;
        for (int i = 0; i < count; ++i) {
            auto& canvas = strips[i].canvas;
#ifdef PUCK_TIMING
            if (trial.mode != timing::Art::Partial || i != 2)
#endif
                canvas.reset(lv_canvas_create(lv_screen_active()));
            if (!canvas) {
                // Destroy every LVGL reference before its pixel storage.
                for (auto& strip : strips)
                    strip.canvas.reset();
                pixels.reset();
                return;
            }
            lv_obj_add_flag(canvas.get(), LV_OBJ_FLAG_HIDDEN);
            lv_canvas_set_buffer(canvas.get(), pixels.get() + i * bytes, width, rows, LV_COLOR_FORMAT_RGB565);
        }
        timing::mark("cache", bytes * count);
    }

    void paint(lv_layer_t* layer, int left, int top, float scale) {
        if (!pixels) {
            timing::Span draw("uncached");
            return render(layer, left, top, scale, viewport);
        }

        // Anchor the grid to the opening view. A short swipe back and forth
        // then fits in five strips, including the part just beyond the bezel.
        if (!origin)
            origin = top;
        const int offset = top - *origin;
        auto prepare = [&](int row, bool speculative) -> Strip& {
            const int slot = (row % count + count) % count;
            auto& strip = strips[slot];
            const int imageTop = *origin - row * rows;
            const bool hit = strip.scale == scale && strip.top == imageTop && strip.left >= left &&
                             strip.left - left <= width - viewport;
#ifdef PUCK_TIMING
            trial.reuse(slot, hit, speculative);
#endif
            if (!hit) {
                timing::Span work(speculative ? "ahead" : "strip");
                const int imageLeft = left + (width - viewport) / 2;
                lv_layer_t buffer;
                lv_canvas_init_layer(strip.canvas.get(), &buffer);
                lv_draw_buf_clear(buffer.draw_buf, nullptr);
                render(&buffer, imageLeft, imageTop, scale, rows);
                lv_canvas_finish_layer(strip.canvas.get(), &buffer);
                strip.scale = scale;
                strip.left = imageLeft;
                strip.top = imageTop;
            }
            return strip;
        };
        const int first = int(std::floor(double(layer->_clip_area.y1 - offset) / rows));
        for (int row = first; offset + row * rows <= layer->_clip_area.y2; ++row) {
            const auto& strip = prepare(row, false);
            const int y = offset + row * rows;
            const int x = left - strip.left;
            lv_draw_image_dsc_t image;
            lv_draw_image_dsc_init(&image);
            image.src = lv_canvas_get_image(strip.canvas.get());
            const lv_area_t area{x, y, x + width - 1, y + rows - 1};
            lv_draw_image(layer, &image, &area);
        }
#ifdef PUCK_TIMING
        if (layer->_clip_area.y2 >= viewport - 1)
            trial.ahead(left, top, scale, offset, rows, prepare);
#endif
    }

    void render(lv_layer_t* layer, int left, int top, float scale, int height) const {
        lv_matrix_t transform;
        lv_matrix_identity(&transform);
        lv_matrix_translate(&transform, left, top);
        lv_matrix_scale(&transform, scale, scale);
        auto* vector = lv_draw_vector_dsc_create(layer);
        lv_draw_vector_dsc_set_transform(vector, &transform);
        lv_draw_svg_render(vector, shapes.get());
        lv_draw_vector(vector);
        lv_draw_vector_dsc_delete(vector);
        const puck::Paint p{layer};
        for (const auto& label : labels) {
            const int y = top + int(std::lround((label.y - label.size * 0.35f) * scale));
            if (y < -32 || y > height + 32)
                continue;
            p.text(left + int(std::lround(label.x * scale)), y, puck::ui::diameter, label.text,
                   font(label.size * scale), 0xf7f9fc);
        }
    }
};
} // namespace

Handset loadDrawing(std::string_view role) {
    timing::Span read("readmap");
    auto record = remote_store::loadProfile(role);
    auto source = std::make_shared<const remote_store::Identity>(std::move(record.source));
    auto open = [source]() -> DrawHandset {
        timing::Span make("makeart");
        auto drawing = std::make_shared<Drawing>();
        {
            timing::Span parse("parseart");
            const auto artwork = remote_store::artwork(*source);
            parse.finish();
            legends(artwork.get(), drawing->labels);
            drawing->shapes.reset(lv_svg_render_create(artwork.get()));
            if (!drawing->shapes)
                throw std::runtime_error("Remote artwork unavailable");
        }
        drawing->prepareCache();
        return [drawing](lv_layer_t* layer, int left, int top, float scale) {
            drawing->paint(layer, left, top, scale);
        };
    };
    return {std::move(record.profile), std::move(open), [source] { return source->current(); }};
}
} // namespace live_room
