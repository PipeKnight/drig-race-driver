// 0x00B36760: the scalar deleting destructor of a physics object that
// releases its own memory with the CRT heap.
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include <stdlib.h>

struct HeapShapeSet
{
    HeapShapeSet();
    virtual ~HeapShapeSet(); // 0xB366D0
    static void operator delete(void* p) { free(p); }
};

// The constructor makes this unit emit the vtable and its deleting destructor.
HeapShapeSet::HeapShapeSet() {}
