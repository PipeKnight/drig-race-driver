// 0x00B83150: removes an interned type name from the registry and frees its text.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2G_NAMES
#include "b2G.h"

void TypeRegistry::remove(const char* name)
{
    if (name) {
        NameSet::iterator it = names.find(name);
        if (it != names.end()) {
            const char* text = *it;
            names.erase(it);
            name_heap.free((void*)text);
        }
    }
}
