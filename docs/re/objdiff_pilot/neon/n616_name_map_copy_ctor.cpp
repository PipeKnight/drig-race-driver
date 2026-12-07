// 0x00A6D650: copy constructor of the name map tree: copies the comparator and allocators, makes
// the head node and copies the other tree.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"  // the name map type as b2A spells it (HeapAllocator, 0xA6BE00-0xA6BFA0)

template class std::_Tree<std::_Tmap_traits<SmallString*, NeonObject*, NameLess,
                          HeapAllocator<std::pair<SmallString* const, NeonObject*> >, false> >;
