// 0xAAA060 std::_Uninit_copy for FixedStr<260> (vector growth)
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

typedef FixedStr<0x104> PathStr;
template PathStr* std::_Uninit_copy<PathStr*, PathStr*, std::allocator<PathStr> >(PathStr*, PathStr*, PathStr*, std::allocator<PathStr>&, std::_Nonscalar_ptr_iterator_tag, std::_Range_checked_iterator_tag);
