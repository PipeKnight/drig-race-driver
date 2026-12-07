// 0x00B2F860: destroys a range of six-word tracks in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

template<class T> void NeonVector<T>::destroy(T* from, T* to)
{
    for (; from != to; ++from) {
        T* track = from;
        track->~T();
    }
}

template void NeonVector<VecTrack>::destroy(VecTrack*, VecTrack*);
