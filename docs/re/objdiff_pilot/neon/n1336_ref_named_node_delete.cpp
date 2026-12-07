// 0x00ACD000: the scalar deleting destructor of a named node that carries a reference callback
// (the callback kind is assumed from the neighbouring functions); memory goes back to the named pool.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3C.h"

template struct RefNamedNode<RefKindG>;
