// 0x00AACB30 QueuedRequest::set_kind1
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind1(const char* name, const OpRef& r)
{
    path = name;
    op = r;
    kind = 1;
}
