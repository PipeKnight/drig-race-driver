// 0x00AD8070: waits for worker tasks, then steps the world's body and shape round-robin cursors.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99.82%): the new body's first shape is loaded into another register.
#include "b1B.h"

void SimWorld::advance_cursors()
{
    if (threaded_b && active_b && tasks_b)
        events_b.wait_all();

    if (!body_cursor) {
        body_cursor = bodies;
    } else {
        body_cursor = body_cursor->next;
        if (!body_cursor)
            body_cursor = bodies;
    }

    if (shape_cursor)
        shape_cursor->cursor_mark = false;
    SimBody* body;
    if (!shape_body) {
        body = bodies;
    } else {
        if (shape_cursor)
            shape_cursor = shape_cursor->next;
        if (shape_cursor)
            goto mark;
        body = shape_body->next;
    }
    select_shape_body(body);
mark:
    if (shape_cursor)
        shape_cursor->cursor_mark = true;
}
