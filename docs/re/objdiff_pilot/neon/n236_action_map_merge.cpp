// 0x00ADB3F0: merges another action map's actions for one device into this map.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (90.11%): ebp pushed inside the loop instead of the prologue, the found check repeats j < n,
// and the three context words are stored in a different order (same as n232).
#define _SECURE_SCL 0
#include <vector>
#include "b1B.h"

struct HeapAlloc {
    Heap* heap;
    HeapAlloc(Heap* h) : heap(h) {}
    HeapAlloc(const HeapAlloc& o) : heap(o.heap) {}
    HeapAlloc copy() const throw();                        // 0x46A760
};
// The STL allocator over the engine heap; copies go through HeapAlloc::copy.
template<class T> struct EngineAllocator {
    typedef T value_type; typedef T* pointer; typedef const T* const_pointer;
    typedef T& reference; typedef const T& const_reference;
    typedef size_t size_type; typedef ptrdiff_t difference_type;
    template<class U> struct rebind { typedef EngineAllocator<U> other; };
    HeapAlloc impl;
    EngineAllocator(Heap* h) : impl(h) {}
    EngineAllocator(const EngineAllocator& o) : impl(o.impl.copy()) {}
    template<class U> EngineAllocator(const EngineAllocator<U>& o) : impl(o.impl.copy()) {}
    pointer address(reference x) const { return &x; }
    pointer allocate(size_type n) { return (pointer)impl.heap->alloc(n * sizeof(T), 1); }
    pointer allocate(size_type n, const void*) { return allocate(n); }
    void deallocate(pointer p, size_type) { impl.heap->free(p); }
    void construct(pointer p, const T& v) { new ((void*)p) T(v); }
    void destroy(pointer p) { p->~T(); }
    size_type max_size() const { return 0x3FFFFFFF; }
};
template<class T, class U> bool operator==(const EngineAllocator<T>&, const EngineAllocator<U>&) { return true; }
template<class T, class U> bool operator!=(const EngineAllocator<T>&, const EngineAllocator<U>&) { return false; }

struct InputBindingNode;

// The action map's context: the heap and two words handed to every action.
struct ActionContext : Context {
    int a;
    int b;
};

struct InputMap { bool has_device(const char* device); };  // 0xADA9B0, works on an action's bindings

struct InputAction {
    Heap* heap;                                     // +0x00
    int a;                                          // +0x04
    int b;                                          // +0x08
    const char* name;                               // +0x0C
    std::vector<InputBindingNode*, EngineAllocator<InputBindingNode*> > bindings; // +0x10
    __forceinline InputAction(const ActionContext& c) : heap(c.heap), a(c.a), b(c.b), bindings(EngineAllocator<InputBindingNode*>(heap)) {}
    int merge(InputAction* other, const char* device);  // 0xADAF90
};

struct ActionMap {
    virtual ~ActionMap();
    virtual InputAction* action(unsigned i);
    ActionContext context;                          // +0x04
    std::vector<InputAction*, EngineAllocator<InputAction*> > actions; // +0x10
    unsigned count();                               // 0x83DB50
    __forceinline InputAction* find(InputAction* entry)
    {
        unsigned n = count();
        unsigned j;
        for (j = 0; j < n; j++)
            if (str_compare(entry->name, actions[j]->name) == 0)
                break;
        return j < n ? actions[j] : 0;
    }
    int merge(ActionMap* other, const char* device);
};

// Merges the other map's actions that use the device into this map, creating missing actions by name.
int ActionMap::merge(ActionMap* other, const char* device)
{
    unsigned n = other->actions.size();
    for (unsigned i = 0; i < n; i++) {
        InputAction* entry = other->action(i);
        if (!((InputMap*)entry)->has_device(device))
            continue;
        InputAction* target = find(entry);
        if (!target) {
            target = new (&context, 1) InputAction(context);
            target->name = entry->name;
            actions.push_back(target);
        }
        target->merge(entry, device);
    }
    return 0;
}
