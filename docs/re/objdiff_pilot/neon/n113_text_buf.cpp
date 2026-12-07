// 0x00A67550, 0x00A67610: text buffer helpers: drop leading characters, find the last
// occurrence of a substring.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1A.h"

int TextBuf::trim_front(unsigned count)
{
    unsigned len = neon_strlen(text);
    if (count > len)
        return neon_error(0x22, "Trim length larger than the string size");
    char* dst = text;
    for (unsigned i = count; i <= len; i++)
        *dst++ = text[i];
    return 0;
}

bool TextBuf::find_last(const char* sub, unsigned* pos)
{
    unsigned len = neon_strlen(text);
    unsigned sub_len = neon_strlen(sub);
    for (char* p = text + len - 1; p >= text; p--) {
        if (neon_strncmp(p, sub, sub_len) == 0) {
            *pos = p - text;
            return true;
        }
    }
    return false;
}
