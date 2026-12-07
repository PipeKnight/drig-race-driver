// 0x00ADB2B0: copies another action map: a new action for each of its actions.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (86.52%): prologue and scheduling, as in n232: the original saves all four registers in the
// prologue and loads the three context words before storing them.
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

struct XmlCursor {
    char pad0[0x2C];
    ~XmlCursor();                                   // 0xA67710
    XmlCursor elements(const char* name);           // 0xA680E0
    bool valid();                                   // 0xA67770
    void advance();                                 // 0xA67CF0
};
struct IndexTable;
struct InputBindingNode;

// The action map's context: the heap and two words handed to every action.
struct ActionContext : Context {
    int a;
    int b;
};

struct InputAction {
    Heap* heap;                                     // +0x00
    int a;                                          // +0x04
    int b;                                          // +0x08
    const char* name;                               // +0x0C
    std::vector<InputBindingNode*, EngineAllocator<InputBindingNode*> > bindings; // +0x10
    InputAction(const ActionContext& c) : heap(c.heap), a(c.a), b(c.b), bindings(EngineAllocator<InputBindingNode*>(heap)) {}
    ~InputAction();                                                                  // 0x843C30
    int assign(InputAction* other);                                                  // 0xADAE00
};

struct ActionMap {
    virtual ~ActionMap();
    virtual InputAction* action(unsigned i);
    ActionContext context;                          // +0x04
    std::vector<InputAction*, EngineAllocator<InputAction*> > actions; // +0x10
    int copy(ActionMap* other);
};

int ActionMap::copy(ActionMap* other)
{
    unsigned count = other->actions.size();
    for (unsigned i = 0; i < count; ++i) {
        InputAction* action = new (&context, 1) InputAction(context);
        action->assign(other->action(i));
        actions.push_back(action);
    }
    return 0;
}
