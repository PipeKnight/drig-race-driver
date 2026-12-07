// 0x00B2E540: grows a transform-track array by at least the given count (by half when that is more),
// never past the capacity limit, which reports error 12.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

template<class T> int NeonVector<T>::grow(unsigned extra)
{
    unsigned need = capacity + extra;
    if (need > limit)
        return neon_error(12, "Max capacity limit reached. Increase capacity. size=(%d/%d), max=%d, grow=%d",
                          size(), capacity, limit, extra);
    unsigned cap = capacity + capacity / 2;
    if (cap < need)
        cap = need;
    else if (cap > limit)
        cap = limit;
    return set_capacity(cap, ~0u);
}

template int NeonVector<XformTrack>::grow(unsigned);
