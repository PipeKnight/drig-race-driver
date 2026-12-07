// 0x00B25390: constructor of the island body task: an empty member set on the given heap
// allocator and a wake event that becomes the first entry of its wait list.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (99.03%): same instructions; the original builds the first allocator copy in the
// third argument slot and reuses the first for the last copy, this source takes one more stack
// slot for it (stack slot packing).
#define _SECURE_SCL 0
#include "neon.h"
#include <set>
#include <functional>

struct Heap {
    virtual void v00(); virtual void v04();
    virtual void* alloc(unsigned size, int flags); // +0x08
    virtual void v0c();
    virtual void free(void* p);      // +0x10
};
struct HeapAlloc {
    Heap* heap;
    HeapAlloc copy() const;          // 0x46A760: out-of-line handle copy
};
template<class T> struct HeapAllocator {
    typedef T value_type;
    typedef T* pointer;
    typedef T& reference;
    typedef const T* const_pointer;
    typedef const T& const_reference;
    typedef size_t size_type;
    typedef ptrdiff_t difference_type;
    template<class U> struct rebind { typedef HeapAllocator<U> other; };
    HeapAlloc impl;
    HeapAllocator() { impl.heap = 0; }
    explicit HeapAllocator(const HeapAlloc& h) : impl(h) {}
    ~HeapAllocator() {}
    HeapAllocator(const HeapAllocator& o) : impl(o.impl.copy()) {}
    template<class U> HeapAllocator(const HeapAllocator<U>& o) : impl(o.impl.copy()) {}
    pointer address(reference x) const { return &x; }
    const_pointer address(const_reference x) const { return &x; }
    pointer allocate(size_type n) { return impl.heap ? (pointer)impl.heap->alloc(n * sizeof(T), 1) : 0; }
    pointer allocate(size_type n, const void*) { return allocate(n); }
    void deallocate(pointer p, size_type) { if (impl.heap) impl.heap->free(p); }
    void construct(pointer p, const T& v) { new ((void*)p) T(v); }
    void destroy(pointer p) { p->~T(); }
    size_type max_size() const { size_type n = (size_type)(-1) / sizeof(T); return 0 < n ? n : 1; }
};
template<class T, class U> bool operator==(const HeapAllocator<T>& a, const HeapAllocator<U>& b) { return a.impl.copy().heap == b.impl.copy().heap; }
template<class T, class U> bool operator!=(const HeapAllocator<T>& a, const HeapAllocator<U>& b) { return !(a == b); }

struct WaitEvent {                   // a Win32 event wrapper (b1C.h Event)
    WaitEvent(int manual, int initial); // 0xA6FDF0
    virtual ~WaitEvent();            // 0xA6FE20
    int handle;
};
struct EventList {
    WaitEvent* items[0x40];
    unsigned count;                  // +0x100
    EventList() : count(0) {}
    int add(WaitEvent* event)
    {
        if (count >= 0x40)
            return neon_error(0x21, "Waitable list is full. max=%d", 0x40);
        items[count] = event;
        ++count;
        return 0;
    }
};

class TaskBase {
public:
    TaskBase(int a, int b);          // 0x40EF10
    virtual ~TaskBase();             // 0x40EF70
    int pad04[7];
};

class IslandBody : public TaskBase {
public:
    typedef std::set<NeonObject*, std::less<NeonObject*>, HeapAllocator<NeonObject*> > MemberSet;
    IslandBody(const HeapAlloc& heap, int a, int b);
    virtual ~IslandBody();
    MemberSet members;               // +0x20
    WaitEvent wake;                  // +0x38
    EventList events;                // +0x40
};

IslandBody::IslandBody(const HeapAlloc& heap, int a, int b)
    : TaskBase(a, b), members(std::less<NeonObject*>(), HeapAllocator<NeonObject*>(heap)), wake(0, 0)
{
    events.add(&wake);
}
