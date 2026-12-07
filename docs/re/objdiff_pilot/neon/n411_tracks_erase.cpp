// 0x00B35B00: removes a range of named tracks and moves the following tracks down;
// an out-of-range or empty range reports error 0x21.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (97%): the two EH temporaries of the placement new are stored in the opposite order; scheduling wall.
#include "b2F.h"

template<class T> int NeonVector<T>::erase(T* from, T* to)
{
    if (from < first || to > last || from >= to)
        return neon_error(0x21, "Error: iterator out of bounds. size=(%d/%d)", size(), capacity);
    destroy(from, to);
    T* end = last;
    last = end - (to - from);
    for (T* p = to; p != end; ++p, ++from) {
        new ((void*)from) T(*p);
        p->~T();
    }
    return 0;
}

template int NeonVector<NamedTrack>::erase(NamedTrack*, NamedTrack*);
