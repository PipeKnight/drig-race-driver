// 0x00B2DF20: changes the capacity of a transform-track array: growing moves the tracks into new
// heap storage, shrinking destroys the tracks past the new end and trims the block in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (90%): the original keeps the new storage on the stack and uses ebx only in the move loop.
#include "b2C.h"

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

template int NeonVector<XformTrack>::set_capacity(unsigned, unsigned);
