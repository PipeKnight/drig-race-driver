// 0x00ADB590: vector<InputBindingNode*>::_Xlen, throws length_error (VC8 STL instantiation).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (95.43%): instructions identical; the EH handler is ICF-shared (mapped by b2A) and the target size excludes the int3 after the throw.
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
template void std::vector<InputBindingNode*, EngineAllocator<InputBindingNode*> >::_Xlen();
