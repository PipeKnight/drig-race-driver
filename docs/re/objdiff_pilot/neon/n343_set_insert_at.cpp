// 0x00B257C0: links a new red node below a given parent of the member set and rebalances
// the red-black tree (the library tree insert).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"
#include <stdexcept>

inline void BodySet::rotate_left(SetNode* where)
{
    SetNode* pivot = where->right;
    where->right = pivot->left;
    if (!pivot->left->is_nil)
        pivot->left->parent = where;
    pivot->parent = where->parent;
    if (where == head->parent)
        head->parent = pivot;
    else if (where == where->parent->left)
        where->parent->left = pivot;
    else
        where->parent->right = pivot;
    pivot->left = where;
    where->parent = pivot;
}

SetIter BodySet::insert_at(bool add_left, SetNode* where, IslandBody* const& key)
{
    if (0x3FFFFFFF - 1 <= size)
        throw std::length_error("map/set<T> too long");
    SetNode* node = buy_node(head, where, head, reinterpret_cast<PhysIsland* const&>(key), 0);
    ++size;
    if (where == head) {
        root() = node;
        leftmost() = node;
        rightmost() = node;
    } else if (add_left) {
        left_of(where) = node;
        if (where == leftmost())
            leftmost() = node;
    } else {
        right_of(where) = node;
        if (where == rightmost())
            rightmost() = node;
    }
    for (SetNode* p = node; parent_of(p)->color == 0; ) {
        if (parent_of(p) == left_of(parent_of(parent_of(p)))) {
            where = right_of(parent_of(parent_of(p)));
            if (where->color == 0) {
                parent_of(p)->color = 1;
                where->color = 1;
                parent_of(parent_of(p))->color = 0;
                p = parent_of(parent_of(p));
            } else {
                if (p == right_of(parent_of(p))) {
                    p = parent_of(p);
                    rotate_left(p);
                }
                parent_of(p)->color = 1;
                parent_of(parent_of(p))->color = 0;
                rotate_right(parent_of(parent_of(p)));
            }
        } else {
            where = left_of(parent_of(parent_of(p)));
            if (where->color == 0) {
                parent_of(p)->color = 1;
                where->color = 1;
                parent_of(parent_of(p))->color = 0;
                p = parent_of(parent_of(p));
            } else {
                if (p == left_of(parent_of(p))) {
                    p = parent_of(p);
                    rotate_right(p);
                }
                parent_of(p)->color = 1;
                parent_of(parent_of(p))->color = 0;
                rotate_left(parent_of(parent_of(p)));
            }
        }
    }
    root()->color = 1;
    return SetIter(node);
}
