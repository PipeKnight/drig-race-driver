// 0x00A6A1C0: the destructor of a physics-body wrapper class; it resets
// its own vtable (0xD3A758) and tail-calls the base destructor (0xA7E1A0).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).

class PhysObject
{
public:
    virtual ~PhysObject(); // 0xA7E1A0
};

class PhysBodyHandle : public PhysObject
{
public:
    virtual ~PhysBodyHandle();
};

PhysBodyHandle::~PhysBodyHandle() {}
