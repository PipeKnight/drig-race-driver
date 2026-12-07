// 0x00A68B00: add an attribute to the open start tag, rejecting invalid or repeated names.
// The original passes the constant 1 where its messages name the element.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2A.h"

int XmlWriter::attribute(const char* name, const char* value)
{
    if (!open_tag)
        return neon_error(5, "Document not ready to write attributes");
    if (!is_name(name)) {
        abort();
        return neon_error(0x16, "Invalid attribute name='%s'", name);
    }
    for (char* p = tag + *tag; p != top; p += *p) {
        if (neon_strcmp(name, p + 1) == 0) {
            abort();
            return neon_error(0x25, "Specified attribute already used on this element, elem='%s', attr='%s'",
                              (const char*)1, name);
        }
    }
    int result = push_name(name, false);
    if (result != 0) {
        abort();
        return result;
    }
    CountScope scope;
    write(" ");
    write(name);
    write("=\"");
    write_escaped(value);
    write("\"");
    if (scope.count != 0) {
        abort();
        return neon_error(5, "Error writing XML attr='%s', value='%s', elem='%s'", name, value,
                          (const char*)1);
    }
    return 0;
}
