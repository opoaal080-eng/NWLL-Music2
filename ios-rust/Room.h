#include <stdint.h>
#include <stdbool.h>
void *nw_room_create(double rate, uint32_t channels, bool concert);
void nw_room_drop(void *room);
bool nw_room_render(void *room, void *data, uint32_t frames, uint32_t first,
                    uint32_t channels, uint32_t bits, float depth);
void *nw_stage_create(double rate);
void nw_stage_drop(void *stage);
void nw_stage_render(void *stage, void *left, void *right, uint32_t frames, uint32_t bits);
void *nw_meter_create(double rate, uint64_t session);
void nw_meter_drop(void *meter);
void nw_meter_render(void *meter, const void *samples, uint32_t frames, uint32_t channels, uint32_t bits);
