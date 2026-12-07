// 0x00A65830: constructor of a fixed record: every field and the name buffer start zeroed.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (61%): the original rematerialises the zero for the tail after the memset call.
#include "b1A.h"
BlockRecord::BlockRecord()
{
    id = 0;
    kind = 0;
    a = 0;
    b = 0;
    c = 0;
    time0 = 0;
    time1 = 0;
    memset(name, 0, sizeof(name));
    tail.clear();
}
