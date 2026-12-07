// The glyph map's node allocation with a value (0xB83F40), freeing the node if the copy throws.
#define B2G_GLYPHS
// Wall 66.49%: the catch(...) funclet lies outside the reference range, and the original
// materialises the heap test as setne/test where b2A.h's HeapAllocator gives test/je.
#include "b2G.h"

typedef GlyphMap::_Mybase GlyphTree;
template GlyphTree::_Nodeptr GlyphTree::_Buynode(GlyphTree::_Nodeptr, GlyphTree::_Nodeptr,
                                                 GlyphTree::_Nodeptr, const GlyphTree::value_type&, char);
