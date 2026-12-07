// 0xAA6090 NamedShared constructor
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

NamedShared::NamedShared(SharedRef t, const StrBase& n) : target(t), name(n.c_str())
{
}
