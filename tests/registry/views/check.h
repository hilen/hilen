#ifndef VIEW_CHECK_H
#define VIEW_CHECK_H
#include <hilen_ui.h>
#include <CoreGraphics/CoreGraphics.h>

static int32_t sample(HlCanvas canvas, int32_t x, int32_t y) {
    if ((size_t)x >= CGBitmapContextGetWidth(canvas) || (size_t)y >= CGBitmapContextGetHeight(canvas)) return -1;
    const uint8_t *pixels = CGBitmapContextGetData(canvas);
    return pixels[y * CGBitmapContextGetBytesPerRow(canvas) + x * 4 + 2];
}

static int64_t ink(HlCanvas canvas, int32_t top, int32_t bottom) {
    int64_t total = 0;
    for (int y = top; y < bottom; y++)
        for (int x = 0; x < CGBitmapContextGetWidth(canvas); x++)
            if (sample(canvas, x, y) < 70) total++;
    return total;
}
#endif
