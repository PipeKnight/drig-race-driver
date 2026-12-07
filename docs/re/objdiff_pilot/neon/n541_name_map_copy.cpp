// 0x00A6BFA0: copies another name map's tree and size, then finds the new extremes.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::_Tree<std::_Tmap_traits<SmallString*, NeonObject*, NameLess, HeapAllocator<std::pair<SmallString* const, NeonObject*> >, false> >;
