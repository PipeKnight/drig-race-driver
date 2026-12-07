// 0x00A68760: write text with the five XML special characters replaced by entities, buffered
// in 256-byte chunks.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99.8%): code bytes equal; the references into the escape table (+1, +9) cannot pair in objdiff.
#include "b2A.h"

static inline int find_escape(char c)
{
    for (unsigned i = 0; i < 5; ++i)
        if (c == xml_escapes[i].ch)
            return i;
    return -1;
}

int XmlWriter::write_escaped(const char* text)
{
    const char* end = text + neon_strlen(text);
    const char* in = text;
    bool full = false;
    char buffer[256];
    char* out = buffer;
    int result = 0;
    while (in < end && result == 0) {
        char c = *in;
        int i = find_escape(c);
        if (i == -1) {
            *out++ = c;
            ++in;
        } else if (out + xml_escapes[i].length < buffer + sizeof(buffer)) {
            memcpy(out, xml_escapes[i].text, xml_escapes[i].length);
            out += xml_escapes[i].length;
            ++in;
        } else {
            full = true;
        }
        if (in == end || out == buffer + sizeof(buffer) || full) {
            result = stream->write(buffer, out - buffer);
            out = buffer;
            full = false;
        }
    }
    return result;
}
