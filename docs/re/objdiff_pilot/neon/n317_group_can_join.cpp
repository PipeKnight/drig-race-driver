// 0x00B25250: adds a task to the group once, together with its done event.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

bool IslandBody::can_join(PhysIsland* island)
{
    bool ok = false;
    IslandBody* key = reinterpret_cast<IslandBody*>(island);
    std::pair<SetNode*, bool> inserted = members.insert(key);
    if (inserted.second && events.add(&island->done) == 0)
        ok = true;
    return ok;
}
