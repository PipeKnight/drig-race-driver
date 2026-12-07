// 0x00A77F00: queues an operation that hands a buffer to the first mount of a path that accepts
// it (device slot 11), after checking the buffer alignment. "write", "writable" and "read_only"
// are interpretations; the last argument is unused.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

OpRef FileSystem::write(const char* path, int* buffer, int a, int b, int c, int)
{
    ScopedLock guard(&lock);
    NameString rest(0);
    FileMount* mount = find_mount(0, path, &rest, false);
    OpRef op = new (&op_heap) FileOperation(mount ? mount->device : 0, &op_heap, -1, OpRef());
    if (op == OpRef()) {
        neon_error(0xC, "Failed to allocate op");
        return op;
    }
    if (check_alignment && *buffer % alignment > 0) {
        op->finish(neon_error(0xE, "The buffer is not aligned to %d bytes", alignment), 0, 0);
        return op;
    }
    if (mount) {
        do {
            if (!mount->read_only || mount->writable) {
                mount->device->write(rest.text, buffer, a, b, c, op, -1);
                goto queued;
            }
            mount = find_mount(mount, path, &rest, false);
        } while (mount);
        op->finish(0x1e, 0, 0);
    } else {
        op->finish(2, 0, 0);
    }
queued:
    return op;
}
