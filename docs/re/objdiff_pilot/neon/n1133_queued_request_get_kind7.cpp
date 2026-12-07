// 0x00AAD190 QueuedRequest::get_kind7
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::get_kind7(FixedStr<0x104>& name, __int64* pos, int* a, bool* flag, OpRef& r)
{
    name = path;
    *pos = position;
    *a = field158;
    *flag = flag13c;
    r = op;
}
