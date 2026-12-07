// 0x00B2DBE0: changes the capacity of a transform-key array: growing copies the keys into new
// heap storage, shrinking drops the keys past the new end and trims the block in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (92%): register allocation of the scratch cursor in the shrink branch and the limit load.
#include "b2C.h"

template<class T> void NeonVector<T>::destroy(T* from, T* to)
{
    for (; from != to; ++from)
        from->~T();
}

template<class T> int NeonVector<T>::set_capacity(unsigned count, unsigned new_limit)
{
    if (count > capacity) {
        T* storage = (T*)alloc.allocate(count * sizeof(T), align);
        if (!storage)
            return neon_error(12, "Failed to allocate %d bytes for new array capacity", count * sizeof(T));
        if (first) {
            T* end = last;
            T* out = storage;
            for (T* p = first; p != end; ++p, ++out) {
                new ((void*)out) T(*p);
                p->~T();
            }
            alloc.release(first);
        }
        unsigned n = size();
        first = storage;
        last = storage + n;
    } else if (count < capacity) {
        if (count < size()) {
            T* new_last = first + count;
            destroy(new_last, last);
            last = new_last;
        }
        if (count == 0) {
            alloc.release(first);
            first = 0;
            last = 0;
        } else {
            alloc.shrink(first, count * sizeof(T));
        }
    }
    capacity = count;
    limit = new_limit;
    return 0;
}

template int NeonVector<XformKey>::set_capacity(unsigned, unsigned);
