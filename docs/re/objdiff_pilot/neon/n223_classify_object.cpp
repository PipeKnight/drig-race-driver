// 0x00ADA200: finds which of three global registries knows an axis name and its slot there
// (kind 3 and slot -1 when none does).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

void InputBinding::classify(int* slot, int* kind, const char* name, bool flag)
{
    *slot = -1;
    *kind = 3;
    if (!name)
        return;
    *slot = registry0_slot(name, flag);
    if (*slot != -1) {
        *kind = 0;
        return;
    }
    *slot = registry1_slot(name);
    if (*slot != -1) {
        *kind = 1;
        return;
    }
    *slot = registry2_slot(name);
    if (*slot != -1)
        *kind = 2;
}
