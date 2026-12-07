// 0x00B2FA40: appends a named entry to a list: grows it by one, then sets the name and the
// value of the new last entry.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2C.h"

int NamedList::push_back(AnimName name, int value)
{
    set_count(count() + 1);
    set_name(count() - 1, name);
    set_value(count() - 1, value);
    return 0;
}
