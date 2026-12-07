// 0x00ADA560: returns the entry of a name list equal to the given name, or null.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (82.87%): the original tests for an empty list before saving ebp/edi (shrink-wrapped).
#define _SECURE_SCL 0
#include <vector>
#include "b1B.h"

typedef std::vector<const char*, HeapAllocator<const char*> > NameList;

const char* __stdcall find_name(const char* name, const NameList* names)
{
    for (NameList::const_iterator it = names->begin(); it != names->end(); ++it) {
        const char* entry = *it;
        if (!str_compare(entry, name))
            return entry;
    }
    return 0;
}
