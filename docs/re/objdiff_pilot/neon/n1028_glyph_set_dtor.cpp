// 0xB84690: GlyphSet's deleting destructor; the node vector frees its buffer through its heap.
#define B2G_GLYPHS
#include "b2G.h"
// Emit the vtable, and with it the deleting destructor, in this unit.
static GlyphSet* make_glyph_set(Heap* heap) { return new (heap) GlyphSet(heap); }
void* glyph_set_factory = (void*)&make_glyph_set;
