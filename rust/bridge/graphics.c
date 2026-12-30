// Only LVGL macros, callbacks, and configuration-dependent descriptors.
// Rust owns all layout, motion, binding, and frame lifetimes.
#include "media_sdk.h"
#include <lvgl.h>

static const lv_font_t* font_for(uint32_t px) {
    switch (px) {
#include "media_fonts.inc"
    default:
        return &lv_font_montserrat_18;
    }
}

int32_t media_lv_height(uint32_t font) {
    return font_for(font)->line_height;
}
int32_t media_lv_width(uint32_t font, int32_t spacing, const char* text) {
    lv_point_t size;
    // Rust fits each line to the available width. Skip LVGL's word-wrap
    // pass here so it only measures glyph advances and kerning once.
    lv_text_get_size(&size, text, font_for(font), spacing, 0, LV_COORD_MAX, LV_TEXT_FLAG_EXPAND);
    return size.x;
}
bool media_lv_glyph(uint32_t font, uint32_t code) {
    lv_font_glyph_dsc_t glyph;
    return lv_font_get_glyph_dsc(font_for(font), &glyph, code, 0) && !glyph.is_placeholder;
}
static void bounds(int32_t* v, const lv_area_t* a) {
    v[0] = a->x1;
    v[1] = a->y1;
    v[2] = a->x2;
    v[3] = a->y2;
}
void media_lv_arc_bounds(int32_t x, int32_t y, int32_t r, int32_t width, int32_t start, int32_t end,
                         int32_t* area) {
    lv_area_t a;
    lv_draw_arc_get_area(x, y, (uint16_t)r, start, end, width, false, &a);
    bounds(area, &a);
}
void media_lv_clip(void* layer, int32_t* area) {
    bounds(area, &((lv_layer_t*)layer)->_clip_area);
}
void media_lv_set_clip(void* layer, int32_t x1, int32_t y1, int32_t x2, int32_t y2) {
    const lv_area_t clip = {x1, y1, x2, y2};
    ((lv_layer_t*)layer)->_clip_area = clip;
}
void media_lv_box(void* layer, int32_t x, int32_t y, int32_t w, int32_t h, int32_t corner, uint32_t fill,
                  uint32_t edge) {
    lv_draw_rect_dsc_t d;
    lv_draw_rect_dsc_init(&d);
    d.bg_color = lv_color_hex(fill);
    d.bg_opa = LV_OPA_COVER;
    d.radius = corner;
    if (edge != UINT32_MAX) {
        d.border_width = 1;
        d.border_color = lv_color_hex(edge);
    }
    const lv_area_t a = {x, y, x + w - 1, y + h - 1};
    lv_draw_rect(layer, &d, &a);
}
void media_lv_arc(void* layer, int32_t x, int32_t y, int32_t r, int32_t width, int32_t start, int32_t end,
                  uint32_t color) {
    lv_draw_arc_dsc_t d;
    lv_draw_arc_dsc_init(&d);
    d.center.x = x;
    d.center.y = y;
    d.radius = (uint16_t)r;
    d.width = width;
    d.start_angle = start;
    d.end_angle = end;
    d.color = lv_color_hex(color);
    lv_draw_arc(layer, &d);
}
void media_lv_line(void* layer, int32_t x1, int32_t y1, int32_t x2, int32_t y2, int32_t width,
                   uint32_t color) {
    lv_draw_line_dsc_t d;
    lv_draw_line_dsc_init(&d);
    d.color = lv_color_hex(color);
    d.width = width;
    d.round_start = d.round_end = 1;
    d.p1.x = x1;
    d.p1.y = y1;
    d.p2.x = x2;
    d.p2.y = y2;
    lv_draw_line(layer, &d);
}
void media_lv_text(void* layer, int32_t x, int32_t y, int32_t w, const char* line, uint32_t font,
                   uint32_t color, uint32_t align, int32_t spacing, bool copy) {
    static const lv_text_align_t alignments[] = {LV_TEXT_ALIGN_LEFT, LV_TEXT_ALIGN_CENTER,
                                                 LV_TEXT_ALIGN_RIGHT};
    lv_draw_label_dsc_t d;
    lv_draw_label_dsc_init(&d);
    d.font = font_for(font);
    d.text = line;
    d.text_local = copy;
    d.color = lv_color_hex(color);
    d.letter_space = spacing;
    d.align = alignments[align];
    const int left = x - w / 2, top = y - d.font->line_height / 2;
    const lv_area_t a = {left, top, left + w - 1, top + d.font->line_height - 1};
    lv_draw_label(layer, &d, &a);
}

static void object_event(lv_event_t* e) {
    void* owner = lv_event_get_user_data(e);
    lv_event_code_t code = lv_event_get_code(e);
    if (code == LV_EVENT_DELETE || code == LV_EVENT_PRESS_LOST) {
        uint32_t event = code == LV_EVENT_DELETE ? MEDIA_LV_EVENT_DELETE : MEDIA_LV_EVENT_LOST;
        media_lv_event(owner, NULL, event, 0, 0);
        return;
    }
    lv_area_t area;
    lv_obj_get_coords(lv_event_get_target_obj(e), &area);
    if (code == LV_EVENT_DRAW_MAIN) {
        media_lv_event(owner, lv_event_get_layer(e), MEDIA_LV_EVENT_DRAW, area.x1, area.y1);
        return;
    }
    lv_point_t p;
    lv_indev_get_point(lv_event_get_indev(e), &p);
    uint32_t event = code == LV_EVENT_PRESSED    ? MEDIA_LV_EVENT_DOWN
                     : code == LV_EVENT_RELEASED ? MEDIA_LV_EVENT_UP
                                                 : MEDIA_LV_EVENT_MOVE;
    media_lv_event(owner, NULL, event, p.x - area.x1, p.y - area.y1);
}
void* media_lv_widget(void* parent, void* owner, int32_t x, int32_t y, int32_t w, int32_t h) {
    lv_obj_t* obj = lv_obj_create(parent);
    if (!obj)
        return NULL;
    lv_obj_remove_style_all(obj);
    lv_obj_set_pos(obj, x, y);
    lv_obj_set_size(obj, w, h);
    lv_obj_remove_flag(obj, LV_OBJ_FLAG_SCROLLABLE);
    const lv_event_code_t events[] = {LV_EVENT_PRESSED,    LV_EVENT_PRESSING,  LV_EVENT_RELEASED,
                                      LV_EVENT_PRESS_LOST, LV_EVENT_DRAW_MAIN, LV_EVENT_DELETE};
    // The Rust owner relies on DELETE to invalidate its handle if a
    // parent screen is removed. Never return a partially wired widget.
    for (unsigned i = 0; i < sizeof(events) / sizeof(events[0]); ++i) {
        if (!lv_obj_add_event_cb(obj, object_event, events[i], owner)) {
            lv_obj_delete(obj);
            return NULL;
        }
    }
    return obj;
}
bool media_lv_full(void* widget) {
    return lv_display_get_render_mode(lv_obj_get_display(widget)) == LV_DISPLAY_RENDER_MODE_FULL;
}
void media_lv_invalidate(void* widget, int32_t x1, int32_t y1, int32_t x2, int32_t y2) {
    lv_area_t a = {x1, y1, x2, y2}, pos;
    lv_obj_get_coords(widget, &pos);
    lv_area_move(&a, pos.x1, pos.y1);
    lv_obj_invalidate_area(widget, &a);
}
void media_lv_background(void* widget, uint32_t color) {
    lv_obj_set_style_bg_color(widget, lv_color_hex(color), 0);
}

#if !defined(ESP_PLATFORM) || defined(PUCK_RAM_TEST)
static void display_event(lv_event_t* event) {
    const lv_area_t* area =
        lv_event_get_code(event) == LV_EVENT_INVALIDATE_AREA ? lv_event_get_param(event) : NULL;
    if (area)
        media_lv_flush(lv_event_get_user_data(event), NULL, area->x1, area->y1, area->x2, area->y2, 0);
    else if (lv_event_get_code(event) == LV_EVENT_REFR_REQUEST)
        media_lv_flush(lv_event_get_user_data(event), NULL, 0, 0, 0, 0, 1);
}
static void flush(lv_display_t* display, const lv_area_t* area, uint8_t* source) {
    uint32_t stride =
        lv_draw_buf_width_to_stride(lv_area_get_width(area), lv_display_get_color_format(display));
    media_lv_flush(lv_display_get_user_data(display), source, area->x1, area->y1, area->x2, area->y2, stride);
    lv_display_flush_ready(display);
}
void* media_lv_display(void* owner, int32_t width, int32_t height, uint32_t depth, uint8_t* buf,
                       uint32_t size, bool full) {
    lv_display_t* display = lv_display_create(width, height);
    if (!display)
        return NULL;
    lv_display_set_color_format(display, depth == 16 ? LV_COLOR_FORMAT_RGB565 : LV_COLOR_FORMAT_XRGB8888);
    lv_display_set_user_data(display, owner);
    lv_display_set_buffers(display, buf, NULL, size,
                           full ? LV_DISPLAY_RENDER_MODE_FULL : LV_DISPLAY_RENDER_MODE_PARTIAL);
    lv_display_set_flush_cb(display, flush);
    lv_display_add_event_cb(display, display_event, LV_EVENT_INVALIDATE_AREA, owner);
    lv_display_add_event_cb(display, display_event, LV_EVENT_REFR_REQUEST, owner);
    return display;
}
static void pointer_read(lv_indev_t* device, lv_indev_data_t* data) {
    const lv_indev_data_t* sample = lv_indev_get_user_data(device);
    if (sample)
        *data = *sample;
}
void* media_lv_pointer(void* screen) {
    lv_indev_t* p = lv_indev_create();
    if (!p)
        return NULL;
    lv_indev_set_type(p, LV_INDEV_TYPE_POINTER);
    lv_indev_set_mode(p, LV_INDEV_MODE_EVENT);
    lv_indev_set_display(p, screen);
    lv_indev_set_read_cb(p, pointer_read);
    return p;
}
void media_lv_send(void* pointer, int32_t x, int32_t y, bool down) {
    lv_indev_data_t sample = {0};
    sample.point.x = x;
    sample.point.y = y;
    sample.state = down ? LV_INDEV_STATE_PRESSED : LV_INDEV_STATE_RELEASED;
    lv_indev_set_user_data(pointer, &sample);
    lv_indev_read(pointer);
    lv_indev_set_user_data(pointer, NULL);
}
#endif
#if defined(ESP_PLATFORM) && !defined(PUCK_RAM_TEST)
#include <esp_heap_caps.h>

#if LV_USE_SVG
uint32_t media_lv_svg_info(void* node, uint32_t* children, float* attrs, const char** text) {
    const lv_svg_node_t* n = node;
    *children = n->base.child_cnt;
    switch (n->type) {
    case LV_SVG_TAG_SVG:
        return MEDIA_LV_SVG_ROOT;
    case LV_SVG_TAG_POLYGON:
        return MEDIA_LV_SVG_POLYGON;
    case LV_SVG_TAG_TEXT:
        for (uint32_t i = 0; i < lv_array_size(&n->attrs); ++i) {
            const lv_svg_attr_t* a = lv_array_at(&n->attrs, i);
            if (a->val_type != LV_SVG_ATTR_VALUE_DATA)
                continue;
            if (a->id == LV_SVG_ATTR_X)
                attrs[0] = a->value.fval;
            if (a->id == LV_SVG_ATTR_Y)
                attrs[1] = a->value.fval;
            if (a->id == LV_SVG_ATTR_FONT_SIZE)
                attrs[2] = a->value.fval;
        }
        return MEDIA_LV_SVG_TEXT;
    case LV_SVG_TAG_CONTENT:
        *text = n->xml_id;
        return MEDIA_LV_SVG_CONTENT;
    default:
        return MEDIA_LV_SVG_OTHER;
    }
}
void* media_lv_svg_child(void* node, uint32_t index) {
    return LV_SVG_NODE_CHILD((lv_svg_node_t*)node, index);
}
void media_lv_vector(void* layer, void* svg, int32_t x, int32_t y, float scale) {
    lv_matrix_t transform;
    lv_matrix_identity(&transform);
    lv_matrix_translate(&transform, x, y);
    lv_matrix_scale(&transform, scale, scale);
    lv_draw_vector_dsc_t* v = lv_draw_vector_dsc_create(layer);
    if (!v)
        return;
    lv_draw_vector_dsc_set_transform(v, &transform);
    lv_draw_svg_render(v, svg);
    lv_draw_vector(v);
    lv_draw_vector_dsc_delete(v);
}
size_t media_lv_rows(int32_t width, int32_t rows, size_t* align) {
    *align = LV_DRAW_BUF_ALIGN;
    return rows * lv_draw_buf_width_to_stride(width, LV_COLOR_FORMAT_RGB565);
}
void* media_lv_pixels(size_t bytes) {
    return heap_caps_malloc(bytes, MALLOC_CAP_SPIRAM);
}
void* media_lv_canvas(void* pixels, int32_t w, int32_t h) {
    lv_obj_t* obj = lv_canvas_create(lv_screen_active());
    if (obj) {
        lv_obj_add_flag(obj, LV_OBJ_FLAG_HIDDEN);
        lv_canvas_set_buffer(obj, pixels, w, h, LV_COLOR_FORMAT_RGB565);
    }
    return obj;
}
void media_lv_strip(void* canvas, void* paint) {
    lv_layer_t layer;
    lv_canvas_init_layer(canvas, &layer);
    lv_draw_buf_clear(layer.draw_buf, NULL);
    media_lv_paint(paint, &layer);
    lv_canvas_finish_layer(canvas, &layer);
}
void media_lv_blit(void* layer, void* canvas, int32_t x, int32_t y, int32_t w, int32_t h) {
    lv_draw_image_dsc_t d;
    lv_draw_image_dsc_init(&d);
    d.src = lv_canvas_get_image(canvas);
    const lv_area_t area = {x, y, x + w - 1, y + h - 1};
    lv_draw_image(layer, &d, &area);
}
#endif
#ifdef PUCK_TIMING
static void display_trace(lv_event_t* event) {
    lv_event_code_t code = lv_event_get_code(event);
    if (code == LV_EVENT_INVALIDATE_AREA)
        media_lv_trace(MEDIA_LV_TRACE_DIRTY, lv_area_get_size(lv_event_get_invalidated_area(event)));
    if (code == LV_EVENT_FLUSH_START)
        media_lv_trace(MEDIA_LV_TRACE_BAND, lv_area_get_size((const lv_area_t*)lv_event_get_param(event)));
    if (code == LV_EVENT_FLUSH_FINISH && lv_display_flush_is_last(lv_event_get_target(event)))
        media_lv_trace(MEDIA_LV_TRACE_LAST, 0);
}
void media_lv_watch(void* display) {
    lv_display_add_event_cb(display, display_trace, LV_EVENT_ALL, NULL);
}
#endif
#endif
#if defined(ESP_PLATFORM) && !defined(PUCK_RAM_TEST)
void media_lv_visible(void* widget, bool visible) {
    if (visible)
        lv_obj_remove_flag(widget, LV_OBJ_FLAG_HIDDEN);
    else
        lv_obj_add_flag(widget, LV_OBJ_FLAG_HIDDEN);
}
void* media_lv_panel(void* parent, uint32_t color) {
    lv_obj_t* panel = lv_obj_create(parent);
    lv_obj_remove_style_all(panel);
    lv_obj_set_size(panel, 466, 466);
    lv_obj_remove_flag(panel, LV_OBJ_FLAG_SCROLLABLE);
    lv_obj_set_style_bg_color(panel, lv_color_hex(color), 0);
    lv_obj_set_style_bg_opa(panel, LV_OPA_COVER, 0);
    return panel;
}
void media_lv_clear(void* panel, bool hide) {
    lv_obj_clean(panel);
    media_lv_visible(panel, !hide);
}
void* media_lv_label(void* parent, const char* text, int32_t x, int32_t y, uint32_t font, uint32_t color,
                     int32_t width, int32_t height) {
    lv_obj_t* obj = lv_label_create(parent);
    lv_label_set_text(obj, text);
    lv_obj_set_style_text_font(obj, font_for(font), 0);
    lv_obj_set_style_text_color(obj, lv_color_hex(color), 0);
    lv_obj_align(obj, LV_ALIGN_CENTER, x, y);
    if (width > 0) {
        lv_obj_set_width(obj, width);
        if (height > 0)
            lv_obj_set_height(obj, height);
        lv_obj_set_style_text_align(obj, LV_TEXT_ALIGN_CENTER, 0);
        lv_label_set_long_mode(obj,
                               height > 0 ? LV_LABEL_LONG_MODE_DOTS : LV_LABEL_LONG_MODE_SCROLL_CIRCULAR);
    }
    return obj;
}
static void clicked(lv_event_t* e) {
    media_lv_pressed(lv_event_get_user_data(e), (uintptr_t)lv_obj_get_user_data(lv_event_get_target_obj(e)));
}
void* media_lv_button(void* parent, void* owner, size_t id, int32_t x, int32_t y, int32_t width,
                      int32_t height, int32_t radius, uint32_t bg, uint32_t pressed) {
    lv_obj_t* b = lv_button_create(parent);
    lv_obj_remove_style_all(b);
    lv_obj_set_size(b, width, height);
    lv_obj_align(b, LV_ALIGN_CENTER, x, y);
    lv_obj_set_style_radius(b, radius, 0);
    lv_obj_set_style_bg_opa(b, LV_OPA_COVER, 0);
    lv_obj_set_style_bg_color(b, lv_color_hex(bg), 0);
    lv_obj_set_style_bg_color(b, lv_color_hex(pressed), LV_STATE_PRESSED);
    lv_obj_set_user_data(b, (void*)id);
    lv_obj_add_event_cb(b, clicked, LV_EVENT_CLICKED, owner);
    return b;
}
static void flushed(lv_event_t* e) {
    (void)e;
    media_lv_flushed();
}
void media_lv_boot(void* display) {
    lv_display_add_event_cb(display, flushed, LV_EVENT_FLUSH_FINISH, NULL);
}
bool media_lv_input(void) {
    return lv_indev_get_next(NULL) != NULL;
}
#endif
#if defined(ESP_PLATFORM) && !defined(PUCK_RAM_TEST)
void media_lv_slot(void* tap, int32_t x, int32_t y, int32_t width, int32_t height, bool opaque) {
    lv_obj_set_size(tap, width, height);
    lv_obj_align(tap, LV_ALIGN_CENTER, x, y);
    lv_obj_set_style_bg_opa(tap, opaque ? LV_OPA_COVER : LV_OPA_TRANSP, 0);
}
#endif
