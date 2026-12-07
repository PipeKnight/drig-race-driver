// 0x00A97910: content manager destructor: waits for the task to go idle, posts the stop
// command (7), waits again, then frees its members.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

ContentManager::~ContentManager()
{
    int status;
    wait(&status, -1);
    post(7);
    wait(&status, -1);
}
