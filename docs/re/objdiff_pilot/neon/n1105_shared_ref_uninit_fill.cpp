// 0x00AA32A0: fills raw storage with copies of one counted reference, undoing it on a throw.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

template void std::_Uninit_fill_n<SharedRef*, unsigned int, SharedRef, std::allocator<SharedRef> >(SharedRef*, unsigned int,
    const SharedRef&, std::allocator<SharedRef>&, std::_Nonscalar_ptr_iterator_tag, std::_Range_checked_iterator_tag);
