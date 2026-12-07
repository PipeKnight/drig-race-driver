// 0xA6FEB0: run a job on the calling thread: initialise it, update it while it stays running and
// shut it down; false when initialisation failed.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

bool Job::run()
{
    running = true;
    if (init()) {
        start();
        while (running)
            update();
        shutdown();
        finish();
        return true;
    }
    shutdown();
    finish();
    return false;
}
