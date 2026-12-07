// 0x00B252D0: destructor of the island body task: wakes its loop, waits for it to finish,
// then the member set and the wake event go. (b1C.h models the same class with its own
// tree, BodySet; this unit needs the library tree shape.)
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (byte-identical): only the call to the tree erase differs by name; the linker folded
// (ICF) the erase of this allocator's tree with the NeonAllocator one (0xA6D590). The
// allocator's release test needs a named bool to give the original setne/test pair.
#define _SECURE_SCL 0
#include "neon.h"
#include <set>
#include <functional>

template<class T> struct QueueAllocator {
    typedef T value_type;
    typedef T* pointer;
    typedef T& reference;
    typedef const T* const_pointer;
    typedef const T& const_reference;
    typedef size_t size_type;
    typedef ptrdiff_t difference_type;
    template<class U> struct rebind { typedef QueueAllocator<U> other; };
    IAllocator* impl;
    QueueAllocator() : impl(0) {}
    template<class U> QueueAllocator(const QueueAllocator<U>& o) : impl(o.impl) {}
    bool valid() const { return impl != 0; }
    pointer address(reference x) const { return &x; }
    const_pointer address(const_reference x) const { return &x; }
    pointer allocate(size_type n);
    pointer allocate(size_type n, const void*) { return allocate(n); }
    void deallocate(pointer p, size_type) { bool ok = impl != 0; if (ok) impl->free(p); }
    void construct(pointer p, const T& v) { new ((void*)p) T(v); }
    void destroy(pointer p) { p->~T(); }
    size_type max_size() const { return 0x7FFFFFFF / sizeof(T); }
};
template<class T, class U> bool operator==(const QueueAllocator<T>&, const QueueAllocator<U>&) { return true; }
template<class T, class U> bool operator!=(const QueueAllocator<T>&, const QueueAllocator<U>&) { return false; }

struct WaitEvent {                   // a Win32 event wrapper (b1C.h Event)
    virtual ~WaitEvent();            // 0xA6FE20
    virtual void wait(int timeout);  // +0x04
    virtual void v08(); virtual void v0c(); virtual void v10();
    virtual void set();              // +0x14
    int handle;
};

class TaskBase {
public:
    virtual ~TaskBase();             // 0x40EF70
    bool running;                    // +0x04
    WaitEvent started;               // +0x08
    WaitEvent finished;              // +0x10
    int pad18, pad1C;
};

class IslandBody : public TaskBase {
public:
    typedef std::set<NeonObject*, std::less<NeonObject*>, QueueAllocator<NeonObject*> > MemberSet;
    virtual ~IslandBody();
    MemberSet members;               // +0x20
    WaitEvent wake;                  // +0x38
    WaitEvent* events[0x40];         // +0x40
    unsigned event_count;            // +0x140
};

IslandBody::~IslandBody()
{
    wake.set();
    finished.wait(-1);
}
