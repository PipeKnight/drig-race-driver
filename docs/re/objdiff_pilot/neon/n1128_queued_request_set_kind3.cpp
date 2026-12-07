// 0x00AACCA0 QueuedRequest::set_kind3
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::set_kind3(const char* name, const OpRef& r)
{
    path = name;
    op = r;
    kind = 3;
}
