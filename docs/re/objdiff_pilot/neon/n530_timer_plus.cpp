// 0x00A6BA30: sum of two stopwatches' elapsed counts.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

__int64 Timer::plus(const Timer& other) const
{
    return elapsed() + other.elapsed();
}
