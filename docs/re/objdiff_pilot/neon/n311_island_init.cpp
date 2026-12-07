// 0x00B24B10: starts an island holding one body and links it at the head of the world's list.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void PhysIslandRef::init(RigidBody* body, IslandWorld* world)
{
    first_joint = 0;
    last_joint = 0;
    first_body = body;
    last_body = body;
    PhysIslandRef* head = world->islands;
    if (head)
        head->prev = this;
    next = head;
    prev = 0;
    root = this;
    world->islands = this;
    body_count = 1;
    joint_count = 0;
    in_island = true;
}
