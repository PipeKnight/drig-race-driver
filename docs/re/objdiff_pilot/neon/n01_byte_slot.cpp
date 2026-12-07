// Slot byte of an owner's descriptor; 0xFF (unset) reads as 32.
//
// Neon matching trial n01: original grid.exe 0x00A6A310 (20 B, physics). Called once, from
// 0x9ED8E0 in the game code.
#include "neon.h"
int ByteSlotOwner::slot() const
{
    signed char s = desc->slot;
    if (s == -1)
        return 32;
    return s;
}
