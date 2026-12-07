// 0x00AACBB0 QueuedRequest::set_kind2
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind2(const char* name, int a, const OpRef& r)
{
    path = name;
    field118 = a;
    op = r;
    kind = 2;
}
