// 0x00A684D0: check that a string is a valid XML element or attribute name.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

bool __stdcall XmlWriter::is_name(const char* name)
{
    char c = *name++;
    if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || c == '_' || c == ':'))
        return false;
    for (c = *name; c != 0; c = *++name) {
        if (!((c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z') || (c >= '0' && c <= '9')
              || c == '_' || c == ':' || c == '-' || c == '.'))
            return false;
    }
    return true;
}
