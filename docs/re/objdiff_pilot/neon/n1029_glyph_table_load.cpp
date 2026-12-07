// Wall 96.28% (other: EH state shape): the original's new-expression region has no state-0
// store and keeps no spill of the new pointer for the placement-delete funclet; this source
// stores both (8 bytes, shifting the frame by 4). A nothrow HeapAlloc::copy removes only part.
// Found: the guarded while loop below is the only node-loop shape that keeps push_back inside
// VC8's inline budget (do/while and for forms leave push_back out of line).
#define B2G_GLYPHS
#include "b2G.h"

void ModelLoader::ensure_loaded()
{
    FontSource* source = owner->fonts;
    if (source) {
        source->prepare();
        FontArray& entries = source->entries;
        for (int i = 0; i < entries.count; ++i) {
            FontEntry* entry = entries.get(i);
            if (entry) {
                GlyphSet* set = new (heap) GlyphSet(heap);
                if (set) {
                    SceneObject* model = entry->model;
                    if (model && model->is_a(font_model_type)) {
                        SceneObject* node = model->children;
                        if (node) {
                            while (node->is_a(glyph_node_type)) {
                                set->nodes.push_back(node);
                                node = node->next;
                                if (!node) break;
                            }
                        }
                    }
                    if (!set->nodes.empty()) {
                        Utf8Char key(entry->code);
                        glyphs.insert(GlyphMap::value_type(key, set));
                        if (key == fallback_glyph_char()) fallback = set;
                    } else {
                        set->~GlyphSet();
                        heap->free(set);
                    }
                }
            }
        }
    }
}
