// 0x00B366D0: destructor of a joint wrapper; it removes the joint from its world's pool and
// destroys it before the body-handle base destructor runs.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// The scene is a named local: reading the world through it puts the later virtual call's
// vtable and function pointer in eax/edx as in the original.
// The name HeapShapeSet is the one units.json already gives this address (n13).

#include "b2F.h"

class HeapShapeSet : public PhysBodyHandle {
public:
    Joint* joint;                                   // +0x14
    HeapShapeSet();
    virtual ~HeapShapeSet();
};

HeapShapeSet::~HeapShapeSet()
{
    JointScene* scene = joint->scene;
    if (JointWorld* world = scene->world)
        world->joints->remove_joint(joint);
    joint->~Joint();
}
