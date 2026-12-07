// 0x00B35780: changes the capacity of a named-track array: growing moves the tracks into new
// heap storage, shrinking destroys the tracks past the new end and trims the block in place.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (87%): the original saves ebx only inside the move block and keeps the new storage on the stack; register allocation wall.
#include "b2F.h"

template<class T> int NeonVector<T>::set_capacity(unsigned count, unsigned new_limit)
{
    if (count > capacity) {
        T* storage = (T*)alloc.heap->alloc(count * sizeof(T), align);
        if (!storage)
            return neon_error(12, "Failed to allocate %d bytes for new array capacity", count * sizeof(T));
        if (first) {
            T* end = last;
            T* out = storage;
            for (T* p = first; p != end; ++p, ++out) {
                new ((void*)out) T(*p);
                p->~T();
            }
            alloc.heap->free(first);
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
            alloc.heap->free(first);
            first = 0;
            last = 0;
        } else {
            alloc.heap->resize(first, count * sizeof(T));
        }
    }
    capacity = count;
    limit = new_limit;
    return 0;
}

template int NeonVector<NamedTrack>::set_capacity(unsigned, unsigned);
