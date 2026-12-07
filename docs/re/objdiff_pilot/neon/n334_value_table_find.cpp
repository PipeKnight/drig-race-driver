// 0x00B25C00: binary search of the sorted value table for a key id; -1 when absent.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

int ValueTable::find(const ValueKey* key)
{
    int found = -1;
    ValueEntry* list = entries;
    if (list) {
        unsigned id = key->id;
        int lo = 0;
        int hi = count - 1;
        int mid = count / 2;
        while (found == -1 && hi - lo >= 0) {
            unsigned at = list[mid].id;
            if (at == id) {
                found = mid;
            } else {
                if (at > id)
                    hi = mid - 1;
                else
                    lo = mid + 1;
                mid = (lo + hi) / 2;
            }
        }
    }
    return found;
}
