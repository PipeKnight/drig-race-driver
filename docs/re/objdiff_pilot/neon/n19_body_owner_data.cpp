// 0x00A6A1F0: returns the user data of the object that owns a physics
// body, or null when the body has no owner (used by the AI obstruction
// test, docs/AI_AVOID_RECOVERY_RESEARCH.md).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).

struct BodyOwner
{
    char pad[0x50];
    void* user_data; // +0x50
};

struct BodyCore
{
    char pad[0xDC];
    BodyOwner* owner; // +0xDC
};

struct BodyHandle
{
    void* vtable;
    int id;
    BodyCore* core; // +0x08
    void* owner_data();
};

void* BodyHandle::owner_data()
{
    BodyOwner* o = core->owner;
    if (o)
        return o->user_data;
    return 0;
}
