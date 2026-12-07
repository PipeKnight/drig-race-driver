// 0x00A6BE00: first name map node whose name is not ordered before the key.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (98%): the two string pointers for the comparison land in swapped registers.
#define B2A_STL
#include "b2A.h"

template class std::_Tree<std::_Tmap_traits<SmallString*, NeonObject*, NameLess, HeapAllocator<std::pair<SmallString* const, NeonObject*> >, false> >;
