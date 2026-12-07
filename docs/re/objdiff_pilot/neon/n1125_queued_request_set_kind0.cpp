// 0xAACA40 QueuedRequest::set_kind0
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind0(const char* name, int a, const OpRef& r)
{
    path = name;
    field114 = a;
    op = r;
    kind = 0;
}
