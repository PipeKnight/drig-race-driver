// 0xA6D1F0: std::set<NeonObject*>::erase of one node over the engine allocator: unlinks and
// rebalances the red-black tree, frees the node and returns the next position.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

template ObjectTables::ObjectSet::iterator
ObjectTables::ObjectSet::_Mybase::erase(ObjectTables::ObjectSet::iterator);
