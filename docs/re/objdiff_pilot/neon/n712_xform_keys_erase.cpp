// 0x00B2E1E0: removes a range of transform keys and moves the following keys down;
// an out-of-range or empty range reports error 0x21.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

template<class T> void NeonVector<T>::destroy(T* from, T* to)
{
    for (; from != to; ++from)
        from->~T();
}

template<class T> int NeonVector<T>::erase(T* from, T* to)
{
    if (from < first || to > last || from >= to)
        return neon_error(0x21, "Error: iterator out of bounds. size=(%d/%d)", size(), capacity);
    destroy(from, to);
    T* end = last;
    last = end - (to - from);
    for (; to != end; ++to, ++from) {
        new ((void*)from) T(*to);
        to->~T();
    }
    return 0;
}

template int NeonVector<XformKey>::erase(XformKey*, XformKey*);
