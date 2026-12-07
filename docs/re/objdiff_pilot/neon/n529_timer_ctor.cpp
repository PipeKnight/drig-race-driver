// 0x00A6B960: starts a stopwatch at the current counter value and records the frequency.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

Timer::Timer()
{
    start = now();
    stop = 0;
    PerfCount f;
    QueryPerformanceFrequency(&f);
    frequency = f.quad;
}
