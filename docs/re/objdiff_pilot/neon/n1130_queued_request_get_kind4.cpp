// 0x00AACDF0 QueuedRequest::get_kind4
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::get_kind4(FixedStr<0x104>& name, __int64* pos, __int64* a, int* b, bool* flag, OpRef& r)
{
    name = path;
    *pos = position;
    *a = field128;
    *b = field130;
    *flag = flag13c;
    r = op;
}
