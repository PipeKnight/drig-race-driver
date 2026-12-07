// 0x00A6CF30: builds the job system (the same object as the object tables of n619): the heap
// handle, four empty trees whose allocators copy that handle, the flag at +0x64, then starts the
// configured workers and jobs (0xA6CE40).
// The trees use b2A.h's HeapAllocator; this unit spells it out because it also needs the
// allocator's construction from a plain heap handle, which b2A.h does not declare. The names
// match b2A.h's, so the tree helpers mangle the same.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include <stddef.h>
#include <new>
#include <map>
#include <set>

class Heap {
public:
    virtual void v0();
    virtual void v1();
    virtual void* alloc(size_t size, int align);    // slot 2
    virtual void* resize(void* p, size_t size);     // slot 3
    virtual void free(void* p);                     // slot 4
};
struct HeapAlloc {
    Heap* heap;
    HeapAlloc copy() const;                         // 0x46A760: out-of-line handle copy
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
    ~HeapAllocator() {}
    HeapAllocator(const HeapAlloc& h) : impl(h) {}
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

int __stdcall neon_strcmp(const char* a, const char* b); // 0xA66720
struct SmallString {
    int pad0;
    char* data;                                     // +0x04
};
struct NameLess {
    bool operator()(const SmallString* a, const SmallString* b) const
    {
        return neon_strcmp(a->data, b->data) < 0;
    }
};
struct NeonObject;
struct ObjectGroup;
struct Worker;
struct Job;
struct ConfigNode;

struct JobSystem {
    typedef std::map<Worker*, Job*, std::less<Worker*>,
                     HeapAllocator<std::pair<Worker* const, Job*> > > JobMap;
    typedef std::set<NeonObject*, std::less<NeonObject*>, HeapAllocator<NeonObject*> > ObjectSet;
    typedef std::map<SmallString*, NeonObject*, NameLess,
                     HeapAllocator<std::pair<SmallString* const, NeonObject*> > > NameMap;
    typedef std::map<SmallString*, ObjectGroup*, NameLess,
                     HeapAllocator<std::pair<SmallString* const, ObjectGroup*> > > GroupMap;
    HeapAlloc alloc;                                // +0x00
    JobMap jobs;                                    // +0x04
    ObjectSet owned;                                // +0x1C
    NameMap named;                                  // +0x34
    GroupMap groups;                                // +0x4C
    bool flag;                                      // +0x64
    JobSystem(ConfigNode* config, const HeapAlloc& heap, bool flag);
    void start(ConfigNode* config);                 // 0xA6CE40
};

JobSystem::JobSystem(ConfigNode* config, const HeapAlloc& heap, bool flag_)
    : alloc(heap),
      jobs(std::less<Worker*>(), heap),
      owned(std::less<NeonObject*>(), heap),
      named(NameLess(), heap),
      groups(NameLess(), heap),
      flag(flag_)
{
    start(config);
}
