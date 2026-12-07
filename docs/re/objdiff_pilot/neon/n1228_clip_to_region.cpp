// 0x00A987E0: clips a 64-bit byte range of a content source against one region of it: how far
// into the region the range starts, how much of the region it covers and how much of the
// region is left after its end.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int __stdcall clip_to_region(int source, unsigned __int64 start, unsigned __int64 stop,
                             const ContentRegion* region, unsigned* skip, unsigned* length,
                             unsigned* rest)
{
    *skip = 0;
    *length = 0;
    *rest = 0;
    int result = 0;
    unsigned __int64 end = region->offset + region->size;
    if (source == region->source) {
        if (start >= region->offset && start < end) {
            result = 1;
            *skip = (unsigned)(start - region->offset);
            *length = (unsigned)(end - start);
        }
        if (stop > region->offset && stop <= end) {
            result |= 2;
            *rest = (unsigned)(end - stop);
            *length = (unsigned)(stop - region->offset) - *skip;
        }
    }
    return result;
}
