// 0x00A98600: std::vector<ContentEntry, HeapAllocator>::push_back for the content list.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

template void std::vector<ContentEntry, HeapAllocator<ContentEntry> >::push_back(const ContentEntry&);
