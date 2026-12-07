// 0xA6D590: std::set<NeonObject*>::erase of a range over the engine allocator: clears the tree
// when the range is everything, else erases node by node.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

template ObjectTables::ObjectSet::iterator
ObjectTables::ObjectSet::_Mybase::erase(ObjectTables::ObjectSet::iterator,
                                        ObjectTables::ObjectSet::iterator);
