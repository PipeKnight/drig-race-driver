// 0x00A667C0: wildcard match of a string against a pattern ('*' any run, '?' zero or one
// character, '!' exactly one character, '\' escapes the next pattern character).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (55.56%): block layout; the original keeps one "str++; jump to top" copy per branch.
#include "b1A.h"

enum { ESCAPE = 0x5C }; // backslash

bool __stdcall wildcard_match(const char* pat, const char* str)
{
    for (;;) {
        if (*str == 0)
            break;
        char c = *pat;
        if ((c == '*' || c == '?' || c == '!') && c != ESCAPE) {
            pat++;
            if (c != '!') {
                if (c == '?') {
                    if (wildcard_match(pat, str))
                        return true;
                } else {
                    while (*str) {
                        if (wildcard_match(pat, str))
                            return true;
                        str++;
                    }
                    break;
                }
            }
            str++;
            continue;
        }
        if (c == ESCAPE)
            pat++;
        if (*pat != *str)
            return false;
        pat++;
        str++;
    }
    while (*pat == '*' || *pat == '?')
        pat++;
    return *pat == 0;
}
