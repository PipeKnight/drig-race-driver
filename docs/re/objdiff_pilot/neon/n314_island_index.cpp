// 0x00B24C90: numbers the island's bodies (fixed ones skipped when asked) and lets every
// joint pick up the new numbers and settle.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void PhysIslandRef::index_members()
{
    RigidBody* body = first_body;
    unsigned slot = 0;
    for (unsigned i = 0; i < body_count; ++i) {
        if (!skip_fixed || !body->fixed) {
            body->island_slot = slot;
            ++slot;
        }
        body = body->next_in_island;
    }
    ContactBase* joint = first_joint;
    for (unsigned i = 0; i < joint_count; ++i) {
        joint->refresh_indices();
        if (joint->is_contact)
            static_cast<Contact*>(joint)->settle();
        else
            joint->settle();
        joint = joint->next;
    }
}
