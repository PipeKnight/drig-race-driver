// 0x00ADAAE0: copies every action of another action map into this one.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <vector>

struct InputAction {
    int assign(InputAction* other); // 0xADA8B0
};

struct ActionMap {
    virtual ~ActionMap();
    virtual InputAction* action(unsigned i);
    char pad4[0xC];
    std::vector<InputAction*> actions; // +0x10
    int assign(ActionMap* other);
};

int ActionMap::assign(ActionMap* other)
{
    unsigned count = other->actions.size();
    for (unsigned i = 0; i < count; ++i) {
        if (other->action(i))
            (*(actions.begin() + i))->assign(other->action(i));
    }
    return 0;
}
