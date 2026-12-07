// 0x00AA4D20: adds signed offsets to the four channels of a packed colour, clamping each to 0-255.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

void Colour32::add(int dr, int dg, int db, int da)
{
    set(red() + dr, green() + dg, blue() + db, alpha() + da);
}
