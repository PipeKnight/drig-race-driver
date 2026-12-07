// 0x00A9BF60: std::map<unsigned, CountedObject*, HeapAllocator>::insert of one id/object pair.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

template std::pair<CountedObjectMap::iterator, bool>
CountedObjectMap::_Mybase::insert(const CountedObjectMap::value_type&);
