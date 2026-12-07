// Wall 83.51% (register allocation): the original keeps the 0x20 heap-tag alignment in ebx across both inlined
// BlockHeap constructors and calls reserve through eax; the shared b2A.h inline gives edx and immediates.
// 0x00B832B0: constructor of the type-name registry: two block heaps carved from the arena,
// one for the name set's nodes and one for the name texts.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2G_NAMES
#include "b2G.h"

TypeRegistry::TypeRegistry(const ArenaHandle& source, unsigned node_bytes, unsigned text_bytes)
    : arena(source),
      node_heap(arena, node_bytes),
      name_heap(arena, text_bytes),
      names(NameSet::key_compare(), NameSet::allocator_type(&node_heap))
{
}
