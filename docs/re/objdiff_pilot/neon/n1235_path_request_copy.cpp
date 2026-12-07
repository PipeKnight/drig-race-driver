// 0x00A9E060: copy constructor of a path stream request: the request fields, then the path.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

PathRequest::PathRequest(const PathRequest& other)
    : field4(other.field4), field8(other.field8), fieldC(other.fieldC), field10(other.field10),
      field14(other.field14), field18(other.field18), flag(other.flag), field20(other.field20),
      field24(other.field24), path(other.path)
{
}
