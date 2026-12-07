// 0x00A6FF30: destructor of an object that owns one 16-byte block at +0x30 and returns it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

BlockOwner::~BlockOwner()
{
    release_block(block, 0x10);
}
