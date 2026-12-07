// 0x00A6BB80: this stopwatch's elapsed count divided by the other's, 0 when the other is 0.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

__int64 Timer::ratio(const Timer& other) const
{
    __int64 d = other.elapsed();
    if (d != 0)
        return elapsed() / d;
    return 0;
}
