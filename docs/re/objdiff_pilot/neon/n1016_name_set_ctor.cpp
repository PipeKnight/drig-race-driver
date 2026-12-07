// The name set's hash table constructor (0xB835F0): empty node list and nine bucket entries
// pointing at its end, mask and max index 1.
// Wall 99.98% (stack slot): the original saves esp for the by-value allocator copy in the dead
// key_compare parameter slot; VC8 gives this source a local slot (same wall as n526, the map version).
#define B2G_NAMES
#include "b2G.h"

typedef stdext::_Hset_traits<const char*, NameSet::key_compare, HeapAllocator<const char*>, false> NameTraits;
template stdext::_Hash<NameTraits>::_Hash(const NameSet::key_compare&, const NameSet::allocator_type&);
