// 0x00A688C0: open a new element: validate the name, start its tag and push it.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

int XmlWriter::element_begin(const char* name)
{
    if (depth == 0)
        return neon_error(5, "Document has not started, call documentBegin() first");
    if (!is_name(name)) {
        abort();
        return neon_error(0x16, "Invalid element name='%s'", name);
    }
    new_line(1);
    int result = push_name(name, true);
    if (result != 0) {
        abort();
        return result;
    }
    if (stream->write(name, neon_strlen(name)) != 0) {
        abort();
        return neon_error(5, "Error writing XML element elem='%s'", name);
    }
    ++depth;
    open_tag = true;
    return 0;
}
