// 0x00B247C0: counts the owner's items once and answers the cached count afterwards.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

int ItemView::item_count()
{
    if (!counted) {
        count = 0;
        counted = true;
        if (owner)
            for (ListItem* item = owner->items.first(); item; item = item->next())
                ++count;
    }
    return count;
}
