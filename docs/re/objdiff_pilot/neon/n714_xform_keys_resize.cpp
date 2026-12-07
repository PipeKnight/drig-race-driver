// 0x00B2E330: resizes a transform-key array, dropping the tail or appending copies of a fill key.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (95.44%): the loop counter copy is scheduled after the je in the original.
#include "b2C.h"

template<class T> void NeonVector<T>::destroy(T* from, T* to)
{
    for (; from != to; ++from)
        from->~T();
}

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

template int NeonVector<XformKey>::resize(unsigned, const XformKey&);
