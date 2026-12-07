// 0x00B26BF0: sorts the item array by id (selection-style exchange sort).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void ValueBuffer::sort()
{
    for (unsigned i = 0; i < count - 1; ++i) {
        for (unsigned j = i + 1; j < count; ++j) {
            if (data[j]->id < data[i]->id) {
                ValueItem* t = data[i];
                data[i] = data[j];
                data[j] = t;
            }
        }
    }
}
