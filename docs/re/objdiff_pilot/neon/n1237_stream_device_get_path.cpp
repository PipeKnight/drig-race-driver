// 0x00A9EAA0: copies the path of a stream operation, or fails when there is no operation.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (92%): other (alias). The original compares the operation pointer with a constant 0 and keeps it
// in a register across the temporary's destructor; this build re-reads both references from the stack.
#include "b3B.h"

int StreamDevice::get_path(SharedRef op, NameString* path)
{
    if (op != SharedRef()) {
        path->assign(static_cast<StreamOp*>(op.p)->path);
        return 0;
    }
    return neon_error(0x16, "Invalid stream op");
}
