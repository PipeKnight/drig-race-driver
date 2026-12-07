// 0x00B2DEA0: destroys a range of transform tracks in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (93.75%): instruction scheduling of the element loop (as n408).
#include "b2C.h"

template<class T> void NeonVector<T>::destroy(T* from, T* to)
{
    for (; from != to; ++from)
        from->~T();
}

template void NeonVector<XformTrack>::destroy(XformTrack*, XformTrack*);
