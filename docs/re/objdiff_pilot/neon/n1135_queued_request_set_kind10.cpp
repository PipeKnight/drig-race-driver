// 0x00AAD360 QueuedRequest::set_kind10
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind10(const char* name, const OpRef& r)
{
    path = name;
    op = r;
    kind = 10;
}
