// 0x00A668D0: appends a string into a fixed-capacity buffer; true when nothing was cut off.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (97.91% under the bool name): ecx and edx swap roles in the copy loop.
#include "b1A.h"

bool __stdcall str_append(char* dst, const char* src, int capacity)
{
    unsigned len = 0;
    if (dst)
        while (dst[len])
            len++;
    if (!src)
        return true;
    if (len >= (unsigned)capacity)
        return false;
    unsigned room = capacity - len;
    dst += len;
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
