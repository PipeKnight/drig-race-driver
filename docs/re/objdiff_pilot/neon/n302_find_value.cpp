// 0x00B24210: looks a key up in the selected record and answers its value string, or null.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

const char* NameDb::find(const char* key)
{
    for (int i = 0; i < records[current].count; ++i)
        if (str_icompare(key, strings.get(pairs[records[current].first + i].key)) == 0)
            return strings.get(pairs[records[current].first + i].value);
    return 0;
}
