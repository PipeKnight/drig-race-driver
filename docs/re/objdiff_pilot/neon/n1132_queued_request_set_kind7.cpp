// 0x00AAD0E0 QueuedRequest::set_kind7
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind7(const char* name, const __int64& pos, int a, bool flag, const OpRef& r)
{
    path = name;
    position = pos;
    field158 = a;
    flag13c = flag;
    op = r;
    kind = 7;
}
