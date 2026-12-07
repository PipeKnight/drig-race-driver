// 0x00B25720: copies another member tree under this set's head and fixes the extreme links.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void BodySet::copy_from(const BodySet& right)
{
    root() = copy(right.root(), head);
    size = right.size;
    if (!is_nil(root())) {
        leftmost() = min_node(root());
        rightmost() = max_node(root());
    } else {
        leftmost() = head;
        rightmost() = head;
    }
}
