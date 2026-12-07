// 0x00A68620: push an element or attribute name onto the writer's name stack.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

int XmlWriter::push_name(const char* name, bool element)
{
    unsigned length = neon_strlen(name);
    unsigned size = length + 2;
    if (size > 0x80)
        return neon_error(0x54, "XML tag name length too long, len=%d, max=%d", size, 0x80);
    if (size > (unsigned)(stack + stack_size - top))
        return neon_error(0x54, "XML write stack overflow, try increasing stackSize value when constructing");
    if (element)
        tag = top;
    *top++ = (char)size;
    memcpy(top, name, size);
    top += size - 1;
    return 0;
}
