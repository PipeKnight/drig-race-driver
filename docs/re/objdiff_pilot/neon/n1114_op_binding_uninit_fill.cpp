// 0xAA6800 std::_Uninit_fill_n for OpBinding (vector growth)
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

template void std::_Uninit_fill_n<OpBinding*, unsigned int, OpBinding, std::allocator<OpBinding> >(OpBinding*, unsigned int, const OpBinding&, std::allocator<OpBinding>&, std::_Nonscalar_ptr_iterator_tag, std::_Range_checked_iterator_tag);
