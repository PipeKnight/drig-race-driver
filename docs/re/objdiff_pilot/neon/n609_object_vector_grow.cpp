// 0x00A6E8E0: grows an array of object pointers by at least the given count (by half when that is more),
// never past the capacity limit, which reports error 12. Same template as n412 (0xB35BE0) with a
// 4-byte element: the object arrays of the replacement list (0xA6E740, 0xA6E7F0).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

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

template int NeonVector<EngineObject*>::grow(unsigned);
