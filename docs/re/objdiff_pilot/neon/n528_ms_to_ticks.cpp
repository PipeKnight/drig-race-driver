// 0x00A6B860: converts milliseconds to counter ticks at the given frequency.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include <limits.h>
#include "b2A.h"

// Divides first for every frequency above INT_MIN (the test the code makes), so in practice the
// product is only formed for negative frequencies.
__int64 __cdecl ms_to_ticks(__int64 frequency, unsigned ms)
{
    if (frequency > INT_MIN)
        return frequency / 1000 * ms;
    return ms * frequency / 1000;
}
