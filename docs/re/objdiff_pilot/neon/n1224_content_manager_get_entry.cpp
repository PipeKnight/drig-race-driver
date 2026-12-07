// 0x00A97490: copies one content record out under the lock, with a range check.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

int ContentManager::get_entry(unsigned index, ContentEntry* out)
{
    ScopedLock guard(&lock);
    int result = 0;
    unsigned count = entries.size();
    if (index < count)
        *out = entries.begin()[index];
    else
        result = neon_error(0x16, "Content index %u is out of range 0-%u", index, count);
    return result;
}
