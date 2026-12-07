// 0x00B26DA0: finds an item by id with a one-entry cache in front of a binary search.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (39.55%): the reference keeps the search loop unrotated and reloads the item array
// every pass; this source rotates the loop and hoists the array (loop shape not found).
#include "b1C.h"

ValueItem* ValueBuffer::find(const ValueKey* key)
{
    ValueItem* result = 0;
    if (loaded) {
        unsigned id = key->id;
        if (cached_id == id && cached)
            return cached;
        int lo = 0;
        int hi = count - 1;
        int mid = count >> 1;
        while (hi >= lo) {
            unsigned at = data[mid]->id;
            if (at == id) {
                result = data[mid];
                cached = result;
                cached_id = id;
                break;
            }
            if (at > id)
                hi = mid - 1;
            else
                lo = mid + 1;
            mid = (hi + lo) >> 1;
        }
    }
    return result;
}
