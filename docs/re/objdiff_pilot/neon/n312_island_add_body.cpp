// 0x00B24B60: appends a body to the island; the body's own island record is emptied and
// pointed at this island.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void PhysIslandRef::add_body(RigidBody* body)
{
    body->first_joint = 0;
    body->last_joint = 0;
    body->first_body = 0;
    body->last_body = 0;
    body->next = 0;
    body->prev = 0;
    body->body_count = 0;
    body->joint_count = 0;
    body->root = this;
    body->in_island = true;
    last_body->next_in_island = body;
    ++body_count;
    last_body = body;
}
