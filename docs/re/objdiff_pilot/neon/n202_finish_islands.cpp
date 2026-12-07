// 0x00AD8130: after the island step, publishes changed poses, calls member callbacks and
// sleeps or parks islands by their status.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

void SimWorld::finish_islands()
{
    if (threaded_a && active_a && tasks_a)
        events_a.wait_all();

    for (Island* island = islands; island; island = island->next) {
        for (SimBody* body = island->bodies; body; body = body->island_next) {
            if (body->pose_dirty) {
                body->publish_pose();
                body->pose_dirty = false;
            }
        }
        for (IslandMember* m = island->members; m; m = m->next) {
            if (!m->disabled && (m->mode == 1 || m->mode == 2) && m->notify && m->on_active)
                m->on_active(m->user);
        }
        switch (island->status) {
        case 1:
            island->sleep();
            break;
        case 2:
            island->park();
            break;
        }
    }
}
