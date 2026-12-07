// 0x00ADA9B0: tells whether any binding of the input map uses the named device.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <vector>
#include "b1B.h"

struct InputMap {
    char pad0[0x10];
    std::vector<InputBinding*> bindings; // +0x10
    bool has_device(const char* name);
};

bool InputMap::has_device(const char* name)
{
    bool found = false;
    unsigned count = bindings.size();
    for (unsigned i = 0; i < count; ++i) {
        if (!str_compare(name, bindings[i]->info->device_name)) {
            found = true;
            break;
        }
    }
    return found;
}
