// TypeRegistry::~TypeRegistry (0xB83390): empties the name set, drops all name texts at once,
// then the members go in reverse order.
#define B2G_NAMES
#include "b2G.h"

TypeRegistry::~TypeRegistry()
{
    names.clear();
    reset_heap(&name_heap);
}
