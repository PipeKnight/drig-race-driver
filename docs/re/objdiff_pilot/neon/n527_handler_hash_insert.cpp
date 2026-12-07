// 0x00A6B4F0: stdext::_Hash insert for the message hub's handler map: finds the bucket,
// refuses a duplicate key, links the new node and grows the table one bucket at a time.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (85%): the inlined helper set and the register allocation of the insert path differ.
#define B2A_STL
#include "b2A.h"

template class stdext::_Hash<stdext::_Hmap_traits<const char*, MessageHandler*,
    stdext::hash_compare<const char*, TypeNameLess>,
    HeapAllocator<std::pair<const char* const, MessageHandler*> >, false> >;
