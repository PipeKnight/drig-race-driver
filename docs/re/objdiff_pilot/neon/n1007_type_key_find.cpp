// 0x00B830F0: looks a type name up in the registry and returns the interned copy as a key, or
// an empty key for a null or unknown name.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2G_NAMES
#include "b2G.h"

TypeKey TypeRegistry::find(const char* name)
{
    if (name) {
        NameSet::iterator it = names.find(name);
        if (it != names.end())
            return TypeKey(*it);
    }
    return TypeKey();
}
