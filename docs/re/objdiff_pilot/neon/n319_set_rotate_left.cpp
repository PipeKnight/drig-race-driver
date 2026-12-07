// 0x00B25620: the member tree's left rotation around a node.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void BodySet::rotate_left(SetNode* where)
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
