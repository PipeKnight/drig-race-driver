// 0x00AAD270 QueuedRequest::set_kind9
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind9(const char* name, int a, int b, const OpRef& r)
{
    path = name;
    field150 = a;
    field154 = b;
    op = r;
    kind = 9;
}
