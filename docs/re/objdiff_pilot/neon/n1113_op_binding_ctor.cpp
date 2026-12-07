// 0xAA6690 OpBinding constructor from its two references
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

OpBinding::OpBinding(OpRef o, SharedRef t) : op(o), target(t)
{
}
