// 0x00B831B0: copies a type name onto the registry's heap and inserts it into the name set;
// returns the set entry (an existing one when the name was already there).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2G_NAMES
#include "b2G.h"

NameSet::iterator TypeRegistry::add(const char* text, unsigned length)
{
    char* copy = (char*)name_heap.alloc(length + 1, 1);
    str_copy(copy, text, length + 1);
    std::pair<NameSet::iterator, bool> result = names.insert(copy);
    return result.first;
}
