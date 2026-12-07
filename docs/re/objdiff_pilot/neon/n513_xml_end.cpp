// 0x00A69180: close every open element, optionally write a terminating zero byte, and reset.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

int XmlWriter::end(bool terminate)
{
    if (depth == 0)
        return neon_error(5, "Document has not started, call documentBegin() first");
    while (depth > 1)
        element_end();
    if (terminate && stream->put(0) != 0) {
        abort();
        return neon_error(5, "Error writing XML null terminator");
    }
    abort();
    return 0;
}
