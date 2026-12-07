// 0x00A66940: copies a string into a fixed-capacity buffer; true when nothing was cut off.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1A.h"

bool __stdcall str_copy(char* dst, const char* src, int capacity)
{
    if (!src) {
        *dst = 0;
        return true;
    }
    if (!capacity)
        return false;
    unsigned room = capacity;
    while (room > 1) {
        char ch = *src;
        room--;
        if (!ch)
            break;
        *dst++ = ch;
        src++;
    }
    *dst = 0;
    return *src == 0;
}
