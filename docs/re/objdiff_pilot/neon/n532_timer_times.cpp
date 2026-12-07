// 0x00A6BB20: product of two stopwatches' elapsed counts.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

__int64 Timer::times(const Timer& other) const
{
    return elapsed() * other.elapsed();
}
