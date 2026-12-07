// 0x00AAD630 QueuedRequest::set_kind13
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind13(const char* name, int a, const OpRef& r)
{
    path = name;
    field160 = a;
    op = r;
    kind = 13;
}
