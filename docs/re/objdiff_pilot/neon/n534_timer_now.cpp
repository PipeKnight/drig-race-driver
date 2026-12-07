// 0x00A6BBF0: reads the performance counter, kept in step with the tick clock.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (88%): high-half relocations of the 64-bit statics do not pair, and the original keeps the flag value 1 in bl.
#include "b2A.h"

// The first call records the counter frequency and the offset between the counter and
// GetTickCount. Later calls compare the counter with the tick time; when they drift apart by more
// than half a second, the difference is added to the running correction.
__int64 Timer::now()
{
    PerfCount count;
    QueryPerformanceCounter(&count);
    __int64 t = count.quad + correction;
    unsigned long ticks = GetTickCount();
    if (!tick_base_set) {
        tick_base = ticks;
        tick_base_set = true;
    }
    unsigned since = ticks - tick_base;
    if (!calibrated) {
        PerfCount f;
        QueryPerformanceFrequency(&f);
        counter_frequency = f.quad;
        tick_offset = t - ms_to_ticks(f.quad, since);
        calibrated = true;
        return t;
    }
    __int64 drift = ms_to_ticks(counter_frequency, since) + (tick_offset - t);
    __int64 limit = counter_frequency / 2;
    if (drift > limit || drift < -limit) {
        correction += drift;
        t += drift;
    }
    return t;
}
