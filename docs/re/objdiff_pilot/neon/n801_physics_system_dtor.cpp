// 0x00A74DC0: tears down the physics system: releases every wrapper still owning a world
// listener, body or joint (or detaches the bare ones), then the world and the joint pools.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

PhysicsSystem::~PhysicsSystem()
{
    if (scratch)
        allocator->free(scratch);
    while (world->listeners) {
        SimListener* listener = world->listeners;
        PhysObject* owner = listener->owner;
        if (owner)
            owner->~PhysObject();
        else
            listener->~SimListener();
    }
    while (world->bodies) {
        SimBody* body = world->bodies;
        PhysObject* owner = body->owner;
        if (owner)
            owner->~PhysObject();
        else
            body->detach();
    }
    while (world->joints) {
        SimJoint* joint = world->joints;
        PhysObject* owner = joint->owner;
        if (owner)
            owner->~PhysObject();
        else
            joint->detach();
    }
    if (SimWorld* w = world) {
        w->~SimWorld();
        allocator->free(w);
        world = 0;
    }
    release_pool(pools[0]);
    release_pool(pools[1]);
    release_pool(pools[2]);
    release_pool(pools[3]);
}
