// GlyphTable::find (0xB83990): the glyph set for a character; a character the font lacks other
// than the space is cleared and gets the fallback set.
#define B2G_GLYPHS
#include "b2G.h"

GlyphSet* GlyphTable::find(Utf8Char& ch)
{
    GlyphSet* set = 0;
    GlyphMap::iterator it = glyphs.find(ch);
    if (it != glyphs.end()) {
        set = it->second;
    } else if (ch != Utf8Char(" ")) {
        set = fallback;
        ch.clear();
    }
    return set;
}
