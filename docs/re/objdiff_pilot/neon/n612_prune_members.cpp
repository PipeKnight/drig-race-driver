// 0x00A6F100: for every node of a group, removes from the node's track list each track whose type
// is not in the given keep list, inside the node's edit bracket.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

void prune_members(NodeGroup* group, const int* keep_types, unsigned keep_count)
{
    for (unsigned i = 0; i < group->count(); ++i) {
        GroupNode* node = group->node(i);
        MemberList* members;
        node->get_members(&members);
        node->begin_edit(members);
        for (unsigned j = 0; j < members->count(); ++j) {
            int type = members->type(j);
            bool drop = true;
            for (unsigned k = 0; k < keep_count; ++k)
                if (keep_types[k] == type)
                    drop = false;
            if (drop) {
                members->remove(j);
                --j;
            }
        }
        node->end_edit(members);
        node->release(members);
    }
}
