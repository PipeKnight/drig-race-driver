// 0x00AD9EB0: creates one runtime action object per source entry and appends it to the object list.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <vector>
#include "b1B.h"

struct HeapRef {
    Heap* heap;
    HeapRef(const HeapRef& other) : heap(other.heap) {}
};
inline void* operator new(size_t size, const HeapRef& ref) { return ref.heap->alloc(size, 1); }
inline void operator delete(void* p, const HeapRef& ref) { ref.heap->free(p); }

struct ActionSource;
struct RuntimeAction {
    char pad0[0x50];
    RuntimeAction(HeapRef heap);                    // 0xADA180
    void init(ActionSource* source);                // 0xB7C3F0
};

struct ActionRuntime {
    int pad0;
    HeapRef heap;                                   // +0x04
    char pad8[8];
    std::vector<ActionSource*> sources;             // +0x10
    char pad20[0x10];
    std::vector<RuntimeAction*> actions;            // +0x30
    void create_actions();
};

void ActionRuntime::create_actions()
{
    unsigned n = sources.size();
    for (unsigned i = 0; i < n; i++) {
        ActionSource* source = sources[i];
        RuntimeAction* action = new (heap) RuntimeAction(heap);
        action->init(source);
        actions.push_back(action);
    }
}
