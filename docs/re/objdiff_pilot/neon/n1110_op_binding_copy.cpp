// 0xAA5AB0 OpBinding copy constructor
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

OpBinding::OpBinding(const OpBinding& other) : op(other.op), target(other.target)
{
}
