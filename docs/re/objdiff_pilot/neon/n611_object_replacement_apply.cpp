// 0x00A6E740: destroys every object waiting for replacement; each name is copied first so that
// the replacement, when there is one, can take it over after the old object is gone.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

void ObjectReplacement::apply()
{
    for (unsigned i = 0; i < old_objects.size(); ++i) {
        const char* name = old_objects.first[i]->name;
        unsigned length = neon_strlen(name);
        char* copy = static_cast<char*>(mem_alloc(length + 1, 0, 0));
        str_copy(copy, name, length + 1);
        copy[length] = 0;
        delete old_objects.first[i];
        if (replacements.first[i])
            replacements.first[i]->set_name(copy);
        mem_free(copy);
    }
}
