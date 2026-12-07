// The name list's splice (0xB83540): relinks nodes when both lists share a heap, otherwise
// copies the range and erases it from the source.
#define B2G_NAMES
#include "b2G.h"

template void NameList::_Splice(NameList::iterator, NameList&, NameList::iterator,
                                NameList::iterator, NameList::size_type, bool);
