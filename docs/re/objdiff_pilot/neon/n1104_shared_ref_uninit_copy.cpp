// 0x00AA3140: copy-constructs a range of counted references into raw storage, undoing it on a throw.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

template SharedRef* std::_Uninit_copy<SharedRef*, SharedRef*, std::allocator<SharedRef> >(SharedRef*, SharedRef*, SharedRef*,
    std::allocator<SharedRef>&, std::_Nonscalar_ptr_iterator_tag, std::_Range_checked_iterator_tag);
