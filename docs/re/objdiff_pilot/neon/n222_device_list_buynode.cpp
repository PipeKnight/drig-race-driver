// 0x00ADA140: std::list<SimDevice*>::_Buynode over the engine heap allocator: allocates a
// node and constructs its links and value.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <list>
#include "b1B.h"

struct SimDevice;

template class std::list<SimDevice*, HeapAllocator<SimDevice*> >;
