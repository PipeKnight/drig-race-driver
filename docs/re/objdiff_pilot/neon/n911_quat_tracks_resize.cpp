// 0x00B31710: resizes a four-float-track array, destroying the tail or appending copies of a fill track.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2E.h"

template<class T> int NeonVector<T>::resize(unsigned count, const T& fill)
{
    unsigned n = size();
    if (count < n) {
        T* new_last = first + count;
        destroy(new_last, last);
        last = new_last;
    } else if (count > n) {
        if (count > capacity) {
            int result = grow(count - capacity);
            if (result)
                return result;
        }
        for (unsigned i = count - n; i != 0; --i) {
            new ((void*)last) T(fill);
            ++last;
        }
    }
    return 0;
}

template int NeonVector<QuatTrack>::resize(unsigned, const QuatTrack&);
