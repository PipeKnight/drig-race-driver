// 0xA693D0: forwards a flag query to the owned physics object.
#include "neon.h"

struct PhysFlagSource {
    bool query(); // 0xB0F700
};

struct PhysFlagProxy {
    int pad0;
    int pad4;
    PhysFlagSource* source; // +8
    bool query();
};

bool PhysFlagProxy::query()
{
    return source->query() ? true : false;
}
