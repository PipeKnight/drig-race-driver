// 0x00AAD540 QueuedRequest::set_kind12
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind12(const char* name, int a, const OpRef& r)
{
    path = name;
    field15c = a;
    op = r;
    kind = 12;
}
