// 0x00B25A70: copy constructor of the engine-allocated pointer set (VC8 std::_Tree).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (46%): the original allocator copies itself through the out-of-line
// HeapAlloc::copy (0x46A760) at every rebind, which NeonAllocator (neon.h) inlines, and the
// catch funclet lies outside the reference bounds (allocator shape + tool wall).
#define _SECURE_SCL 0
#include "b1C.h"
#include <set>
#include <functional>

typedef std::set<NeonObject*, std::less<NeonObject*>, NeonAllocator<NeonObject*> > ObjectSet;

// The original's tree copy constructor is the library one; this use instantiates it.
void copy_object_set(const ObjectSet& source)
{
    ObjectSet copy(source);
}
