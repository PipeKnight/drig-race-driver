// 0xAA9140 OpMap (std::_Tree) erase(first, last)
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

template class std::_Tree<std::_Tmap_traits<OpRef, void*, std::less<OpRef>, HeapAllocator<std::pair<const OpRef, void*> >, false> >;
