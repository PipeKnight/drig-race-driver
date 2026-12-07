// 0x00B825E0: constructor of a world joint: links the joint into the world's joint list and
// its bodies' lists; a joint between an island body and a free body wakes the island.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (92.5%): the original builds a 16-byte aligned frame (and esp) with no SSE in the body; an
// aligned base, aligned members and an aligned class did not reproduce it (scratch cursor follows).
#include "b2G.h"

WorldJoint::WorldJoint(const JointDesc* desc) : ContactBase(&desc->bodies)
{
    field50 = 0;
    flag48 = false;
    world = desc->world;
    step = world->step;
    field2C = 0;

    world_link.next = desc->world->joints;
    world_link.prev = 0;
    if (world_link.next)
        world_link.next->world_link.prev = this;
    desc->world->joints = this;

    link_a.next = body0->joints_a;
    link_a.prev = 0;
    if (link_a.next)
        link_a.next->link_a.prev = this;
    body0->joints_a = this;

    if (!anchored && body1) {
        link_b.next = body1->joints_b;
        link_b.prev = 0;
        if (link_b.next)
            link_b.next->link_b.prev = this;
        body1->joints_b = this;
        if (body0->island_slot == -1 && body1->island_slot != -1)
            body0->island()->wake_island(body1->island_slot);
        if (body1->island_slot == -1 && body0->island_slot != -1)
            body1->island()->wake_island(body0->island_slot);
    } else if (anchored && body1) {
        link_b.next = anchor_body->joints;
        link_b.prev = 0;
        if (link_b.next)
            link_b.next->link_b.prev = this;
        anchor_body->joints = this;
    } else {
        link_b.next = 0;
        link_b.prev = 0;
    }
}
