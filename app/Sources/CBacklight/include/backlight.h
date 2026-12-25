// C interface of the Rust engine in ../../../../engine. Null pointers are safe.
#pragma once
#include <stdint.h>

typedef struct BLEngine BLEngine;

BLEngine *_Nullable bl_create(void);
// Turns the strip off and stops the engine.
void bl_destroy(BLEngine *_Nullable engine);
// 0 accepted, -1 bad JSON, -2 out of range. A rejected config changes nothing.
int32_t bl_set_config(const BLEngine *_Nullable engine, const char *_Nullable json);
void bl_set_port(const BLEngine *_Nullable engine, const char *_Nullable path);
// 0 off, 1 screen, 2 colour
void bl_set_mode(const BLEngine *_Nullable engine, int32_t mode, uint8_t r, uint8_t g, uint8_t b);
void bl_push_frame(const BLEngine *_Nullable engine, const uint8_t *_Nullable bgra, uint32_t w, uint32_t h, uint32_t stride);
// Raw colours, three bytes per LED. 0 LEDs ends the test.
void bl_set_test(const BLEngine *_Nullable engine, const uint8_t *_Nullable rgb, uint32_t leds);
// 0 no port, 1 connected, 2 busy, 3 error
int32_t bl_status(const BLEngine *_Nullable engine);
uint32_t bl_copy_leds(const BLEngine *_Nullable engine, uint8_t *_Nullable rgb, uint32_t max_leds);
// hmin, hmax, vmin, vmax per LED; four zeros for a light that is off. Returns the count, or a negative error.
int32_t bl_layout(const char *_Nullable layout_json, float *_Nullable rects4, uint32_t max_leds);
// marks: top left, top right, bottom right, bottom left, last. Returns the JSON length, or a negative error.
int32_t bl_layout_from_marks(const char *_Nullable layout_json, const uint16_t *_Nullable marks, char *_Nullable out_json, uint32_t cap);
int32_t bl_default_config(char *_Nullable out_json, uint32_t cap);
