// 0x00AA3790: erases a range of the counted-reference set (everything at once when it spans the set).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

template class std::_Tree<std::_Tset_traits<SharedRef, std::less<SharedRef>, HeapAllocator<SharedRef>, false> >;
