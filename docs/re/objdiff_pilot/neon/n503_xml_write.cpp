// 0x00A68540: write a zero-terminated string to the XML output stream.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

int XmlWriter::write(const char* text)
{
    return stream->write(text, neon_strlen(text));
}
