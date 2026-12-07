// 0x00A68990: close the innermost open element, as " />" when it has no content yet.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

int XmlWriter::element_end()
{
    if (depth <= 1)
        return neon_error(5, "No XML elements to end");
    --depth;
    char* prev = 0;
    char* cur = stack;
    for (; cur != tag; cur += *cur)
        prev = cur;
    tag = prev;
    top = cur;
    const char* name = cur + 1;
    CountScope scope;
    if (open_tag) {
        open_tag = false;
        stream->write(" />", neon_strlen(" />"));
    } else {
        new_line(1);
        stream->write("/", neon_strlen("/"));
        stream->write(name, neon_strlen(name));
        stream->write(">", neon_strlen(">"));
    }
    if (scope.count != 0) {
        abort();
        return neon_error(5, "Error writing XML element ending='%s'", name);
    }
    return 0;
}
