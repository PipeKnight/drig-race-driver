// 0x00A686B0: close a pending start tag, then start a new line indented to the current depth,
// optionally followed by the opening bracket of a tag.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (93%): the unit's name takes an int, while the original tests a byte flag; one lea is scheduled differently.
#include "b2A.h"

void XmlWriter::new_line(int open_bracket)
{
    if (open_tag) {
        top = tag + *tag;
        open_tag = false;
        stream->write(">", neon_strlen(">"));
    }
    char line[64];
    line[0] = '\n';
    unsigned tabs = depth - 1;
    if (tabs >= 61)
        tabs = 61;
    char* out = line + 1;
    for (char* end = line + 1 + tabs; out < end; ++out)
        *out = '\t';
    if (open_bracket)
        *out++ = '<';
    *out = 0;
    stream->write(line, neon_strlen(line));
}
