#include <hilen_ui.h>

// After eight floats, portable ARM64 uses eight-byte slots and Apple packs four-byte floats.
void hilen_portable_hl_canvas_shadow(HlCanvas c, float w, float h, float radius, float dx, float dy,
        float blur, float r, float g, float b, float, float alpha) {
    hl_canvas_shadow(c, w, h, radius, dx, dy, blur, r, g, b, alpha);
}

void hilen_portable_hl_canvas_shape(HlCanvas c, float w, float h, float tl, float tr, float bl, float br,
        float border, float r, float g, float, float b, float, float alpha) {
    hl_canvas_shape(c, w, h, tl, tr, bl, br, border, r, g, b, alpha);
}

void hilen_portable_hl_canvas_gradient(HlCanvas c, float w, float h, float r, float g, float b, float a,
        float r2, float g2, float b2, float, float a2, float, float angle, bool radial,
        float, float x, float, float y, float, float stop) {
    hl_canvas_gradient(c, w, h, r, g, b, a, r2, g2, b2, a2, angle, radial, x, y, stop);
}
