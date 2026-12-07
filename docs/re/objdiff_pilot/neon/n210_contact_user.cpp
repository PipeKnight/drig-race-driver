// 0x00AD91A0: returns the user data of the contact side that belongs to the given body.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

void* ContactView::user_for(BodyRef* ref)
{
    ContactBody* body = ref->body();
    SimOwner* owner;
    if (body == sides->body_a) {
        owner = sides->owner_a;
        if (!owner)
            owner = body->owner;
    } else if (body == sides->dynamic_b()) {
        owner = sides->owner_b;
    } else {
        return 0;
    }
    if (owner)
        return owner->user;
    return 0;
}
