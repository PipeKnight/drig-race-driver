// 0x00B83210: interns a type name and returns it as a key (an empty key for a null name).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2G_NAMES
#include "b2G.h"

TypeKey TypeRegistry::intern(const char* text)
{
    if (text)
        return TypeKey(*add(text, neon_strlen(text)));
    return TypeKey();
}
