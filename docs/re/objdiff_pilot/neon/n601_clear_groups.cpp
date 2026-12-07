// 0xA6C020: free every named object group (its name and the group) through the owner's
// allocator, then empty the group tree.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

void ObjectTables::clear_groups()
{
    for (GroupMap::iterator it = groups.begin(); it != groups.end(); ++it) {
        if (SmallString* name = it->first) {
            name->~SmallString();
            alloc->free(name);
        }
        if (ObjectGroup* group = it->second) {
            group->~ObjectGroup();
            alloc->free(group);
        }
    }
    groups.clear();
}
