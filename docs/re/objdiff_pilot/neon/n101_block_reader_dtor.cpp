// 0x00A65120: destructor of a reader that drops its reference to a shared data block.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (75.55%; 97.89% with /GS): needs the /GS EH cookie; the count test is a load+test, not cmp mem.
#include "b1A.h"
BlockReader::~BlockReader()
{
    if (block) {
        RefCounted* p = block;
        p->refs--;
        if (p->refs == 0) {
            delete block;
            block = 0;
        }
    }
}
