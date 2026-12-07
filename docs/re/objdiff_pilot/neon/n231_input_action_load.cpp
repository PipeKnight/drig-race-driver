// 0x00ADAC10: reads an input action and its axis bindings from an XML element.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99.89%): register allocation; the original keeps the first forwarded argument in ebp, this build the last.
#define _SECURE_SCL 0
#include <vector>
#include "b1B.h"

struct XmlCursor {
    char pad0[0x2C];
    ~XmlCursor();                                   // 0xA67710
    const char* find_attribute(const char* name);   // 0xA67A90
    XmlCursor children(const char* name);           // 0xA67EA0
    bool valid();                                   // 0xA67770
    void advance();                                 // 0xA67CF0
};

struct IndexTable {
    unsigned slot_of(void* key);                    // 0xB5AA80
    const char* name_at(unsigned slot);             // 0xB5AAD0
};

struct HeapRef {
    Heap* heap;
    HeapRef(const HeapRef& other) : heap(other.heap) {}
};
inline void* operator new(size_t size, const HeapRef& ref) { return ref.heap->alloc(size, 1); }
inline void operator delete(void* p, const HeapRef& ref) { ref.heap->free(p); }

struct BindingBuffer {
    int pad0;
    void* data;            // +0x04
    Heap* heap;            // +0x08
    char inline_data[4];   // +0x0C, small-buffer storage
};

struct InputBindingNode {
    Heap* heap;            // +0x00
    int slot;              // +0x04
    int pad8;
    BindingBuffer* buffer; // +0x0C
    char pad10[0x24];
    InputBindingNode(HeapRef heap);                                  // 0x8400B0
    ~InputBindingNode()
    {
        if (BindingBuffer* b = buffer) {
            if (b->data && b->data != b->inline_data)
                b->heap->free(b->data);
            heap->free(b);
        }
        buffer = 0;
    }
    int load(XmlCursor* node, void* a, void* b, void* c);            // 0xADA5A0
};

struct InputAction {
    HeapRef heap;                              // +0x00
    char pad4[8];
    const char* name;                          // +0x0C
    std::vector<InputBindingNode*> bindings;   // +0x10
    int load(XmlCursor* node, IndexTable* table, void* a, void* b, void* c, bool quiet);
};

int InputAction::load(XmlCursor* node, IndexTable* table, void* a, void* b, void* c, bool quiet)
{
    CountScope scope;
    const char* action_name = node->find_attribute("actionName");
    unsigned slot = table->slot_of((void*)action_name);
    if (slot == 0xFFFFFFFF) {
        if (quiet)
            return neon_fail(0x58);
        return neon_error(0x58, "Action name in xml but not in table \"%s\"", action_name);
    }
    name = table->name_at(slot);
    {
    XmlCursor axis = node->children("Axis");
    while (axis.valid()) {
        InputBindingNode* binding = new (heap) InputBindingNode(heap);
        binding->load(&axis, a, b, c);
        if (!scope.count) {
            bindings.push_back(binding);
        } else if (binding) {
            binding->~InputBindingNode();
            heap.heap->free(binding);
        }
        axis.advance();
    }
    }
    return scope.count;
}
