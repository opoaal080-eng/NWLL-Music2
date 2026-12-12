#ifndef NIGHTWELL_CORE_H
#define NIGHTWELL_CORE_H
#include <stddef.h>
#include <stdint.h>
#include <stdbool.h>
#ifdef __cplusplus
extern "C" {
#endif

typedef struct NWSearchRank {
    int64_t score;
    int64_t provider;
    uint64_t owned;
    uint64_t offset;
} NWSearchRank;

uint32_t nw_core_abi_version(void);
/* Reorders the caller-owned array. Returns the length of its sorted best prefix.
 * The pointer must be aligned and valid for count writable entries for the call.
 * No pointer is retained. The suffix has unspecified ordering. */
size_t nw_search_top_k(NWSearchRank *rows, size_t count, size_t limit);

/* Rust client native streaming policy; output is a borrowed UTF-8 byte buffer. */
size_t nw_audio_stream_path(const uint8_t *id, size_t id_len,
    const uint8_t *source, size_t source_len, uint32_t quality,
    bool available, bool quality_requested, uint8_t *output, size_t capacity);
double nw_audio_buffer_seconds(double seconds);
/* iOS only. Return an owned AVURLAsset (+1) to be released by the caller. */
void *nw_audio_create_asset(void *url, void *cookies);

#ifdef __cplusplus
}
#endif
#endif
