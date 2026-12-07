// 0x00A67420: replace every occurrence of one string in a text buffer, failing if the result
// would not fit.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (83%): register allocation of this/lengths; VC8 strength-reduces the copy loop, the original indexes it.
#include "b1A.h"
#include <malloc.h>

const char* __stdcall find_substring(const char* text, const char* sub);   // 0xA66880
void __stdcall str_copy(char* dst, const char* src, int capacity);         // 0xA66940

int TextBuf::replace_all(const char* from, const char* to)
{
    unsigned from_len = neon_strlen(from);
    int growth = neon_strlen(to) - from_len;
    const char* p = find_substring(text, from);
    unsigned new_len = neon_strlen(text);
    while (p && *p) {
        new_len += growth;
        p = find_substring(p + neon_strlen(from), from);
    }
    if (new_len >= (unsigned)capacity)
        return neon_error(0x22, "Replacement would overflow buffer");
    char* tmp = (char*)_alloca(capacity);
    unsigned skip = neon_strlen(from);
    unsigned to_len = neon_strlen(to);
    char* q = (char*)find_substring(text, from);
    while (q && *q) {
        if (growth != 0) {
            const char* tail = q + skip;
            unsigned n = neon_strlen(tail) + 1;
            str_copy(tmp, tail, n);
            char* dst = q + to_len;
            str_copy(dst, tmp, n);
            dst[n] = 0;
        }
        for (unsigned i = 0; i < to_len; i++)
            q[i] = to[i];
        q = (char*)find_substring(q, from);
    }
    return 0;
}
