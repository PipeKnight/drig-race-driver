// The glyph map's head node allocation (0xB84000): links left null, black, not a value.
#define B2G_GLYPHS
#include "b2G.h"

typedef GlyphMap::_Mybase GlyphTree;
template GlyphTree::_Nodeptr GlyphTree::_Buynode();
