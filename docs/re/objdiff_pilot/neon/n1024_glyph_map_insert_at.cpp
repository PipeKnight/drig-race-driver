// 0xB84050: GlyphMap _Tree::_Insert(bool, _Nodeptr, const value_type&), the red-black rebalance.
#define B2G_GLYPHS
#include "b2G.h"
typedef GlyphMap::_Mybase GlyphTree;
template GlyphTree::iterator GlyphTree::_Insert(bool, GlyphTree::_Nodeptr, const GlyphTree::value_type&);
