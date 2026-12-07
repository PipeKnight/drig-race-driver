// 0x00AD9DB0: the entry table destructor: destroys and frees every entry through the owner's
// allocator, then releases the entry array.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99.71%): the entry free call swaps eax and edx for the vtable and slot loads.
#include "neon.h"

// Allocator handle of an engine array.
struct ArrayAlloc {
    IAllocator* impl;
    bool valid() const { return impl != 0; }
};

// A growable array over an engine allocator (vector-like layout).
template<class T> struct HeapArray {
    ArrayAlloc alloc;                // +0x00
    T* first;                        // +0x04
    T* last;                         // +0x08
    T* end;                          // +0x0C
    // The member destructor's release.
    void tidy()
    {
        if (first && alloc.impl)
            alloc.impl->free(first);
        first = 0;
        last = 0;
        end = 0;
    }
    // The explicit release: the owner check goes through a bool.
    void reset()
    {
        if (first) {
            bool owned = alloc.valid();
            if (owned != false)
                alloc.impl->free(first);
        }
        first = 0;
        last = 0;
        end = 0;
    }
    ~HeapArray() { tidy(); }
};

struct TableEntry {
    ~TableEntry();                   // 0x843D00
};

struct EntryTable {
    IAllocator* alloc;               // +0x00
    HeapArray<TableEntry*> entries;  // +0x04
    unsigned count;                  // +0x14
    ~EntryTable();
};

EntryTable::~EntryTable()
{
    for (unsigned i = 0; i < count; ++i) {
        if (TableEntry* entry = entries.first[i]) {
            entry->~TableEntry();
            alloc->free(entry);
        }
    }
    entries.reset();
}
