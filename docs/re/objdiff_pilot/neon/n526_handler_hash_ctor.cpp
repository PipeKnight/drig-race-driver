// 0x00A6B430: stdext::_Hash constructor for the message hub's handler map: empty list, nine
// bucket entries pointing at the end, mask and index limit 1.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99.98%): one stack slot for the saved esp differs.
#define B2A_STL
#include "b2A.h"

template class stdext::_Hash<stdext::_Hmap_traits<const char*, MessageHandler*,
    stdext::hash_compare<const char*, TypeNameLess>,
    HeapAllocator<std::pair<const char* const, MessageHandler*> >, false> >;
