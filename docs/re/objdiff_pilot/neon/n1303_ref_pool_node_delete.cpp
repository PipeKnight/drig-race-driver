// 0x00AC45E0: the scalar deleting destructor of a pool node that carries a reference callback
// (the callback kind is assumed from the neighbouring functions); memory goes back to the node pool.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template struct RefPoolNode<RefKindA>;
