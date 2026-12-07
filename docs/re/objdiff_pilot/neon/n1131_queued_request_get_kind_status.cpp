// 0x00AAD030 QueuedRequest::get_kind_status
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void QueuedRequest::get_kind_status(FixedStr<0x104>& name, int* st, int* a, int* b, int* c, __int64* d, int* e, int* f, OpRef& r)
{
    name = path;
    *st = status;
    *a = field148;
    *b = field14c;
    *c = field124;
    *d = field128;
    *e = field130;
    *f = field150;
    r = op;
}
