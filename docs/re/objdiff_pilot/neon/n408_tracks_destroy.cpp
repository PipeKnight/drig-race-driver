// 0x00B35700: destroys a range of named tracks in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (93%): the original stores the loop pointer at the loop top, this build at the bottom; scheduling wall.
#include "b2F.h"

template<class T> void NeonVector<T>::destroy(T* from, T* to)
{
    for (; from != to; ++from)
        from->~T();
}

template void NeonVector<NamedTrack>::destroy(NamedTrack*, NamedTrack*);
