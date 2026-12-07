// 0x00B827F0: constructor of the joint base from a body pair: copies the bodies and flags,
// clears the island links and marks both island slots unset.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2G.h"

ContactBase::ContactBase(const JointBodies* bodies) : slot0(-1), slot1(-1)
{
    body0 = bodies->body0;
    anchored = bodies->anchored;
    if (anchored)
        anchor_body = bodies->anchor;
    else
        body1 = bodies->body1;
    flag24 = bodies->flag9;
    island_next = 0;
    island_prev = 0;
    island = 0;
}
