// 0x00A6BEA0: copies a name map subtree recursively, freeing the partial copy on failure.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (85%): code identical; the reference range stops before the catch funclet.
#define B2A_STL
#include "b2A.h"

template class std::_Tree<std::_Tmap_traits<SmallString*, NeonObject*, NameLess, HeapAllocator<std::pair<SmallString* const, NeonObject*> >, false> >;
