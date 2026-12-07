// 0x00A68FE0: write an escaped comment on its own line.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

int XmlWriter::comment(const char* text)
{
    if (depth == 0)
        return neon_error(5, "Document has not started, call documentBegin() first");
    CountScope scope;
    new_line(1);
    stream->write("!-- ", neon_strlen("!-- "));
    write_escaped(text);
    stream->write(" -->", neon_strlen(" -->"));
    if (scope.count != 0) {
        abort();
        return neon_error(5, "Error writing XML comment='%s'", text);
    }
    return 0;
}
