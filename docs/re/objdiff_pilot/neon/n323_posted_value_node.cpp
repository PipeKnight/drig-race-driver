// 0x00B26A80: makes a named pool node that carries this source's value in a callback.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

NamedNode* PostedValue::clone(int owner, const char* name)
{
    return new PostedValueNode(owner, name, *this);
}
