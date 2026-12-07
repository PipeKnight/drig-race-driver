// 0x00B818F0: drops every simplex vertex whose "used" flag is clear, highest index first.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2G.h"

void Simplex::keep(const bool* used)
{
    if (count >= 4 && !used[3])
        remove(3);
    if (count >= 3 && !used[2])
        remove(2);
    if (count >= 2 && !used[1])
        remove(1);
    if (count >= 1 && !used[0])
        remove(0);
}
