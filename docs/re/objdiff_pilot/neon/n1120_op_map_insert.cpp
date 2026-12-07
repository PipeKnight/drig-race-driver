// 0xAAA760 OpMap (std::_Tree) insert(value)
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

template class std::_Tree<std::_Tmap_traits<OpRef, void*, std::less<OpRef>, HeapAllocator<std::pair<const OpRef, void*> >, false> >;
