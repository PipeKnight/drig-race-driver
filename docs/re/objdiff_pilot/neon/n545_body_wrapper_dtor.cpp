// 0x00A69C00: destructor of the wrapper that owns a physics body: returns the body to its
// world's pool, destroys every contact and part still attached (through their owning wrapper
// when they have one), then detaches the body.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

BodyWrapper::~BodyWrapper()
{
    BodyScene* scene = body->scene;
    if (BodyPoolWorld* world = scene->world)
        world->pool->remove_joint(body);
    while (body->contacts) {
        BodyContact* contact = body->contacts;
        if (PhysObject* owner = contact->owner)
            owner->~PhysObject();
        else
            contact->~BodyContact();
    }
    while (body->parts_a) {
        BodyPart* part = body->parts_a;
        if (PhysObject* owner = part->owner)
            owner->~PhysObject();
        else
            part->~BodyPart();
    }
    while (body->parts_b) {
        BodyPart* part = body->parts_b;
        if (PhysObject* owner = part->owner)
            owner->~PhysObject();
        else
            part->~BodyPart();
    }
    body->detach();
}
