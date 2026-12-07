// 0x00B310C0: destroys a range of four-float tracks in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

template<class T> void NeonVector<T>::destroy(T* from, T* to)
{
    for (; from != to; ++from) {
        T* track = from;
        track->~T();
    }
}

template void NeonVector<QuatTrack>::destroy(QuatTrack*, QuatTrack*);
