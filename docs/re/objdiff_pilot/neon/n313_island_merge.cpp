// 0x00B24BC0: moves another island's bodies and joints into this one, unlinks it from the
// world's list and leaves it empty, pointing at this island.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void PhysIslandRef::merge(PhysIslandRef* other, IslandWorld* world)
{
    PhysIslandRef* after = other->next;
    PhysIslandRef* before = other->prev;
    if (before)
        before->next = after;
    else
        world->islands = after;
    if (after)
        after->prev = before;

    last_body->next_in_island = other->first_body;
    last_body = other->last_body;
    if (last_joint)
        last_joint->next = other->first_joint;
    if (!first_joint)
        first_joint = other->first_joint;
    if (other->last_joint)
        last_joint = other->last_joint;
    joint_count += other->joint_count;
    body_count += other->body_count;
    for (RigidBody* body = other->first_body; body; body = body->next_in_island)
        body->root = this;

    other->first_joint = 0;
    other->last_joint = 0;
    other->first_body = 0;
    other->last_body = 0;
    other->next = 0;
    other->prev = 0;
    other->joint_count = 0;
    other->body_count = 0;
    other->root = this;
}
