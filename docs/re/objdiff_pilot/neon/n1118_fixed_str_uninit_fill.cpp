// 0xAAA1A0 std::_Uninit_fill_n for FixedStr<260> (vector growth)
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

typedef FixedStr<0x104> PathStr;
template void std::_Uninit_fill_n<PathStr*, unsigned int, PathStr, std::allocator<PathStr> >(PathStr*, unsigned int, const PathStr&, std::allocator<PathStr>&, std::_Nonscalar_ptr_iterator_tag, std::_Range_checked_iterator_tag);
