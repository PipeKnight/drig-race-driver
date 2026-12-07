// 0x00B2E460: removes a range of transform tracks and moves the following tracks down;
// an out-of-range or empty range reports error 0x21.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

template<class T> int NeonVector<T>::erase(T* from, T* to)
{
    if (from < first || to > last || from >= to)
        return neon_error(0x21, "Error: iterator out of bounds. size=(%d/%d)", size(), capacity);
    destroy(from, to);
    T* end = last;
    last = end - (to - from);
    for (; to != end; ++to, ++from) {
        T* track = from;
        new ((void*)track) T(*to);
        to->~T();
    }
    return 0;
}

template int NeonVector<XformTrack>::erase(XformTrack*, XformTrack*);
