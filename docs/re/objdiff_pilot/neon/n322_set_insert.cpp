// 0x00B259B0: inserts a key into the member tree unless it is already there; answers the
// node and whether it was added.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (96.08%): the insert_at result temporary lands in the add_left slot instead of
// where's slot (compiler stack packing); 189 B against 185 B.
#include "b1C.h"

std::pair<SetNode*, bool> BodySet::insert(IslandBody* const& key)
{
    SetNode* try_node = root();
    SetNode* where_node = head;
    bool add_left = true;
    while (!is_nil(try_node)) {
        where_node = try_node;
        add_left = comp(key, try_node->value);
        try_node = add_left ? left_of(try_node) : right_of(try_node);
    }
    SetIter where(where_node);
    if (add_left) {
        if (where == begin())
            return std::pair<SetNode*, bool>(insert_at(true, where_node, key).node, true);
        --where;
    }
    if (comp(where.node->value, key))
        return std::pair<SetNode*, bool>(insert_at(add_left, where_node, key).node, true);
    return std::pair<SetNode*, bool>(where.node, false);
}
