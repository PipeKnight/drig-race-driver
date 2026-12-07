// 0x00AA3E40: inserts a counted reference into the set unless it is already there.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

template class std::_Tree<std::_Tset_traits<SharedRef, std::less<SharedRef>, HeapAllocator<SharedRef>, false> >;
