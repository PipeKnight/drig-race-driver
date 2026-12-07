// 0x00B2DD20: copy constructor of a transform-key array: takes the source's heap, alignment,
// capacity and limit, then copies the keys into the new storage.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

template<class T> NeonVector<T>::NeonVector(const NeonVector& o)
    : alloc(o.alloc), first(0), last(0), capacity(0), limit(~0u), align(o.align)
{
    if (set_capacity(o.capacity, o.limit) == 0) {
        const T* to = o.last;
        T* out = first;
        for (const T* from = o.first; from != to; ++from, ++out)
            new ((void*)out) T(*from);
        last = first + o.size();
    }
}

template NeonVector<XformKey>::NeonVector(const NeonVector<XformKey>&);
