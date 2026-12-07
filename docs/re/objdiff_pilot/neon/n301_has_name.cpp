// 0x00B24150: answers whether any name of the first record equals the text (no case).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

bool NameDb::has_name(const char* text)
{
    for (int i = 0; i < records->count; ++i)
        if (str_icompare(text, strings.get(pairs[records->first + i].key)) == 0)
            return true;
    return false;
}
