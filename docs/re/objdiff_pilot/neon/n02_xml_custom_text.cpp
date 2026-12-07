// XML writer: write caller-formatted text into the document, optionally on a new line.
//
// Neon matching trial n02: original grid.exe 0x00A69100 (125 B, physics block). A write failure
// closes the document and reports error 5.
#include "neon.h"
int XmlWriter::custom_text(const char* text, bool on_new_line)
{
    if (!started)
        return neon_error(5, "Document has not started, call documentBegin() first");
    if (on_new_line)
        new_line(0);
    if (stream->write(text, neon_strlen(text)) != 0) {
        started = 0;
        open_tag = false;
        pending = 0;
        depth = base_depth;
        return neon_error(5, "Error writing XML custom text='%s'", text);
    }
    return 0;
}
