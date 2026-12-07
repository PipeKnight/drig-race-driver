// The name set's bucket vector assign(count, value) (0xB834F0), used by clear().
#define B2G_NAMES
#include "b2G.h"

typedef std::vector<NameList::iterator, HeapAllocator<NameList::iterator> > NameBuckets;
template void NameBuckets::_Assign_n(NameBuckets::size_type, const NameList::iterator&);
