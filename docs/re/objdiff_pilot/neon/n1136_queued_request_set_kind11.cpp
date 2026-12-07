// 0x00AAD430 QueuedRequest::set_kind11
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind11(const char* name, int a, int b, int c, const OpRef& r)
{
    path = name;
    field118 = a;
    field11c = b;
    field120 = c;
    op = r;
    kind = 11;
}
