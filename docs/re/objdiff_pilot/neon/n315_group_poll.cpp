// 0x00B25140: waits for any of the group's events; a wake that asks to stop stops the task,
// otherwise the first member with a ready job runs it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

void IslandBody::poll()
{
    int code;
    {
        unsigned index = 0;
        EventList& list = events;
        if (wait_for_multiple(list.items, list.count, -1, 0, &index) != 0)
            return;
        code = list.items[index]->result();
    }
    if ((&wake)->take(&code)) {
        stop();
        return;
    }
    SetIter last = members.end();
    for (SetIter it = members.begin(); it != last; ++it) {
        Job* job = (*it)->take_ready();
        if (job) {
            job->run();
            return;
        }
    }
}
