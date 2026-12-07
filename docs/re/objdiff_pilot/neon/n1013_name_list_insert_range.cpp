// The name list's range insert (0xB83440), out of line for the set's splice between lists on
// different heaps: the library's forward-iterator _Insert, unwinding the inserted nodes on throw.
#define B2G_NAMES
#include "b2G.h"

template void NameList::_Insert<NameList::iterator>(NameList::iterator, NameList::iterator,
                                                    NameList::iterator, std::forward_iterator_tag);
