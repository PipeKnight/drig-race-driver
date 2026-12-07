// 0x00AACD20 QueuedRequest::set_kind4
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind4(const char* name, const __int64& pos, __int64 a, int b, bool flag, const OpRef& r)
{
    path = name;
    position = pos;
    field128 = a;
    field130 = b;
    flag13c = flag;
    op = r;
    kind = 4;
}
