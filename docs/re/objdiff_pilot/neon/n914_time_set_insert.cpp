// 0x00B32100: std::set<float> (engine heap allocator) tree insert: links a new red node with
// the given key below a parent and rebalances the red-black tree. The set collects the
// distinct key times of an animation (node 0x00B31920).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2E_TIMESET
#include "b2E.h"

template TimeSet::iterator TimeSet::_Mybase::_Insert(bool, TimeSet::_Mybase::_Nodeptr, const float&);
