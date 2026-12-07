// 0x00A68590: start a document: check the stream and write the XML declaration.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

int XmlWriter::begin()
{
    if (depth != 0)
        return neon_error(0x25, "Document already in progress");
    if (!stream->writable())
        return neon_error(0x16, "Supplied stream must be writable");
    const char* header = "<?xml version=\"1.0\" encoding=\"UTF-8\" ?>";
    if (stream->write(header, neon_strlen(header)) != 0) {
        abort();
        return neon_error(5, "Error writing XML header");
    }
    depth = 1;
    return 0;
}
