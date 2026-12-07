// 0xB845D0: GlyphMap _Tree::erase(iterator, iterator); the whole-tree case clears via _Erase.
#define B2G_GLYPHS
#include "b2G.h"
typedef GlyphMap::_Mybase GlyphTree;
template GlyphTree::iterator GlyphTree::erase(GlyphTree::iterator, GlyphTree::iterator);
