// 0xAAA620 OpTracker::close
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

// Closes the handle of a tracked operation, forgets it and finishes the operation.
int OpTracker::close(const OpRef& key, int)
{
    OpMap::iterator it = open.find(key);
    if (it != open.end()) {
        CloseHandle(it->second);
        OpRef op = it->first;
        open.erase(it);
        op.op->finish(0x55, 0, 0);
    }
    return 0;
}
