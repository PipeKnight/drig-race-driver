// 0x00B82750: destructor of a world joint: unlinks it from the world's and its bodies' lists.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2G.h"

WorldJoint::~WorldJoint()
{
    remove();
}
