// 0xA6D4C0: std::map<SmallString*, NeonObject*, NameLess>::insert of one value over the engine
// allocator: the new node, or the existing one with the same name and false.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"  // the name map type as b2A spells it (HeapAllocator, 0xA6BE00-0xA6BFA0)

template std::pair<NameMap::iterator, bool> NameMap::_Mybase::insert(const NameMap::value_type&);
