// GlyphTable::GlyphTable (0xB83DA0): an empty glyph map on the given heap, no fallback yet.
#define B2G_GLYPHS
// Wall 86.81% (stack slot): the original keeps the allocator temporaries in the dead parameter
// slots (a 4-byte frame); VC8 gives this source an 8-byte frame of locals.
#include "b2G.h"

GlyphTable::GlyphTable(Heap* heap, FontOwner* owner)
    : heap(heap), owner(owner), glyphs(GlyphMap::key_compare(), GlyphMap::allocator_type(this->heap)),
      fallback(0)
{
}
