// 0x00A6BDB0: allocates an island set node from the engine heap and fills it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"

template class std::_Tree<std::_Tset_traits<PhysIsland*, std::less<PhysIsland*>, HeapAllocator<PhysIsland*>, false> >;
