// 0x00B24510: opens a database image in memory; false unless it starts with the database chunk.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

bool NameDb::open(const void* data, unsigned size)
{
    bool ok = false;
    DataSource source(data, size);
    ChunkCursor cursor(&source);
    if (cursor.tag == 0x7252221A) {
        load(cursor.child());
        ok = true;
    }
    return ok;
}
