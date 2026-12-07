// 0x00A97EF0: std::copy_backward over content records (the non-scalar helper the content
// list instantiates when it inserts).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

template ContentEntry* std::_Copy_backward_opt<ContentEntry*, ContentEntry*, std::random_access_iterator_tag>(
    ContentEntry*, ContentEntry*, ContentEntry*, std::random_access_iterator_tag,
    std::_Nonscalar_ptr_iterator_tag, std::_Range_checked_iterator_tag);
