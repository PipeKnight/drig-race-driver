// 0x00B367D0: destructor of a joint wrapper; it removes the joint from its world's pool and
// destroys it before the body-handle base destructor runs.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// The scene is a named local: reading the world through it puts the later virtual call's
// vtable and function pointer in eax/edx as in the original.
#include "b2F.h"

class UniversalJointHandle : public PhysBodyHandle {
public:
    Joint* joint;                                   // +0x14
    UniversalJointHandle();
    virtual ~UniversalJointHandle();
};

UniversalJointHandle::~UniversalJointHandle()
{
    JointScene* scene = joint->scene;
    if (JointWorld* world = scene->world)
        world->joints->remove_joint(joint);
    joint->~Joint();
}
