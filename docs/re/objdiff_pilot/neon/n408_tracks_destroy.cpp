// 0x00B35700: destroys a range of named tracks in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2F.h"

template<class T> void NeonVector<T>::destroy(T* from, T* to)
{
    for (; from != to; ++from) {
        T* track = from;
        track->~T();
    }
}

template void NeonVector<NamedTrack>::destroy(NamedTrack*, NamedTrack*);
