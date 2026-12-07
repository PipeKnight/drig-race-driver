// 0x00A6BF50: allocates the empty head node of a name map.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::_Tree<std::_Tmap_traits<SmallString*, NeonObject*, NameLess, HeapAllocator<std::pair<SmallString* const, NeonObject*> >, false> >;
