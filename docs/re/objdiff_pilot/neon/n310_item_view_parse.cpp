// 0x00B24A30: parses an XML text (a UTF-8 byte order mark skipped) and, on success, resets
// the cached count and takes the root element as the item owner.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

bool ItemView::parse(const char* text, int)
{
    g_condense_white_space = false;
    if (text[0] == '\xEF' && text[1] == '\xBB' && text[2] == '\xBF')
        text += 3;
    state.parse(text, 0);
    if (!state.error) {
        flag4 = false;
        value8 = 0;
        counted = false;
        count = 0;
        owner = state.root();
        return true;
    }
    return false;
}
