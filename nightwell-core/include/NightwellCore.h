#ifndef NIGHTWELL_CORE_H
#define NIGHTWELL_CORE_H
#include <stddef.h>
#include <stdint.h>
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

#ifdef __cplusplus
}
#endif
#endif
