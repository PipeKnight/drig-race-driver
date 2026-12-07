// 0x00B251F0: removes a member task and its done event from the group.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

bool IslandBody::leave(PhysIsland* island)
{
    bool ok = false;
    SetIter it = members.find(reinterpret_cast<IslandBody*>(island));
    if (it != members.end()) {
        members.erase(it);
        if (events.remove(&island->done) == 0)
            ok = true;
    }
    return ok;
}
