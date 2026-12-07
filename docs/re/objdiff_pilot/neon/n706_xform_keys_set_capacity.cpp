// 0x00B2DBE0: changes the capacity of a transform-key array: growing copies the keys into new
// heap storage, shrinking drops the keys past the new end and trims the block in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Keys are plain data, so shrinking only moves the end pointer (no per-key destruction).
#include "b2C.h"

template<class T> int NeonVector<T>::set_capacity(unsigned count, unsigned new_limit)
{
    if (count > capacity) {
        T* storage = (T*)alloc.allocate(count * sizeof(T), align);
        if (!storage)
            return neon_error(12, "Failed to allocate %d bytes for new array capacity", count * sizeof(T));
        if (first) {
            T* out = storage;
            T* end = last;
            for (T* p = first; p != end; ++p, ++out) {
                new ((void*)out) T(*p);
                p->~T();
            }
            alloc.release(first);
        }
        last = storage + size();
        first = storage;
    } else if (count < capacity) {
        if (count < size())
            last = first + count;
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
