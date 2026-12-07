// 0x00AD8A40: runs one stage of the staged world step and moves to the next stage.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (86.18%): code identical; the switch jump table lies outside the reference symbol size.
#include "b1B.h"

void SimWorld::step_stage()
{
    if (phase == 7)
        contacts->begin_step();
    if (!phase)
        return;
    switch (phase) {
    case 1:
        advance_cursors();
        phase = 2;
        break;
    case 2:
        contacts->collide_dynamic(geometry[geometry_index]);
        phase = 3;
        break;
    case 3:
        contacts->collide_fixed(geometry[geometry_index]);
        phase = 4;
        break;
    case 4:
        contacts->advance(&stats);
        phase = 5;
        break;
    case 5:
        integrate();
        phase = 6;
        break;
    case 6:
        finish_islands();
        phase = 0;
        break;
    }
}
