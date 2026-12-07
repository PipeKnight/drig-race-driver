// 0x00AB2E90: stdext::_Hash::erase(iterator) for a name-keyed hash map (key FixedStr<0x104>):
// moves bucket entries that point at the node on to its successor, then unlinks and frees it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3D.h"
template NamedHashBase::iterator NamedHashBase::erase(NamedHashBase::iterator);
