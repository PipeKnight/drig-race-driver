// 0x00A68870: construct an XML writer over a stream with a name stack of the given size.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99.5%): two member stores come out in swapped order.
#include "b2A.h"

XmlWriter::XmlWriter(XmlStream* s, const HeapAlloc& a, unsigned size)
    : stream(s), alloc(a), depth(0), open_tag(false), stack_size(size)
{
    stack = (char*)a.heap->alloc(size, 1);
    top = stack;
    tag = 0;
}
