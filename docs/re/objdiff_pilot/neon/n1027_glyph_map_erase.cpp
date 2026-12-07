// 0xB84240: GlyphMap _Tree::erase(iterator), the red-black unlink and rebalance.
#define B2G_GLYPHS
#include "b2G.h"
typedef GlyphMap::_Mybase GlyphTree;
template GlyphTree::iterator GlyphTree::erase(GlyphTree::iterator);
