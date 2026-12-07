// The name set's insert (0xB836B0): the library hash table insert, growing the table by one
// bucket when it is too dense.
// Wall ~84.7% (register allocation / instruction selection): the original addresses bucket
// entries through a kept element pointer (lea reg,[vec+i*4]) where VC8 here indexes with a
// scaled base; the same wall as the map version n527 (84.81%).
#define B2G_NAMES
#include "b2G.h"

template NameSet::_Pairib NameSet::_Mybase::insert(const char* const&);
