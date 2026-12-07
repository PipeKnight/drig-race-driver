// Shared declarations of the b3C matching units (0xAC4000-0xAD0000, Neon scene-node kinds,
// reference remapping callbacks and their arrays), written from the original's behaviour as these
// functions need them. NeonVector, HeapAlloc and AnimName are copied from b2F.h; Callback from
// neon.h. The scene-node base is declared here because its copy step keeps the Animation name.
#pragma once
#include <stddef.h>
#include <new>

int neon_error(int code, const char* format, ...);  // 0xA67190
bool __stdcall str_copy(char* dst, const char* src, int capacity); // 0xA66940

// The engine heap interface and a by-value handle to it (as in b2F.h).
class Heap {
public:
    virtual void v0();
    virtual void v1();
    virtual void* alloc(size_t size, int align);    // slot 2
    virtual void* resize(void* p, size_t size);     // slot 3: shrinks in place
    virtual void free(void* p);                     // slot 4
};
struct HeapAlloc {
    Heap* heap;
    HeapAlloc() {}
    HeapAlloc(Heap* h) : heap(h) {}
    void* allocate(size_t size, int align) const { return heap->alloc(size, align); }
    void* shrink(void* p, size_t size) const { return heap->resize(p, size); }
    void release(void* p) const { heap->free(p); }
};
extern Heap* g_anim_heap;                           // 0xEC0A6C

// A growable array over a heap handle (b2F.h), with the members these units add.
template<class T> struct NeonVector {
    HeapAlloc alloc;
    T* first;                                       // +0x04
    T* last;                                        // +0x08
    unsigned capacity;                              // +0x0C, in elements
    unsigned limit;                                 // +0x10, largest capacity allowed
    unsigned align;                                 // +0x14
    NeonVector(Heap* heap, unsigned a)
        : first(0), last(0), capacity(0), limit(~0u), align(a) { alloc.heap = heap; }
    ~NeonVector() { set_capacity(0, ~0u); }
    unsigned size() const { return last - first; }
    int set_capacity(unsigned count, unsigned new_limit);
    int grow(unsigned extra);
    int resize(unsigned count, const T& fill);
    int push_back(const T& value);
    void append(const T* from, const T* to)
    {
        for (; from != to; ++from) {
            if (push_back(*from))
                return;
        }
    }
    void destroy(T* from, T* to)
    {
        for (; from != to; ++from)
            from->~T();
    }
    void clear()
    {
        destroy(first, last);
        last = first;
    }
    void operator=(const NeonVector& other);
};

template<class T> void NeonVector<T>::operator=(const NeonVector& other)
{
    if (this == &other) {
        neon_error(0x16, "Error: cannot assign an array to itself");
    } else {
        destroy(first, last);
        last = first;
        const T* end = other.last;
        for (const T* from = other.first; from != end; ++from) {
            if (push_back(*from))
                return;
        }
    }
}

// An animation target name (b2F.h).
struct AnimName {
    char* text;
    AnimName();                                     // 0xAFF1C0
    AnimName(const AnimName& o);                    // 0xAFF860
    ~AnimName();                                    // 0xAFF7A0
};
class EngineObject;

// A callback object passed by pointer (neon.h); the base destructor is out of line.
struct Callback {
    virtual void invoke();
    ~Callback();                                    // 0xBAE590
};
int neon_dispatch(int a, int b, Callback* callback); // 0xB9A1B0
int neon_post(int target, Callback* callback);       // 0xB97000

// Remapping of object references while nodes are copied: a callback that receives the new
// object for one reference slot. One instantiation (and vtable) per referenced type.
template<class T> struct RefCallback : Callback {
    T** slot;
    RefCallback(T** s) : slot(s) {}
    virtual void invoke();
};
// Resolves the reference `old` in scope `scope` through the global dispatcher, writing the
// new object into *slot.
template<class T> int resolve_ref(int scope, int old, T** slot)
{
    RefCallback<T> callback(slot);
    return neon_dispatch(scope, old, &callback);
}
// Posts a reference slot to one target.
template<class T> int post_ref(int target, T** slot)
{
    RefCallback<T> callback(slot);
    return neon_post(target, &callback);
}
// The copy context of a node copy: its second virtual resolves one reference.
struct CopyContext {
    virtual void v00();
    virtual int dispatch(int scope, int old, Callback* callback); // +0x04
    template<class T> int resolve(int scope, int old, T** slot)
    {
        RefCallback<T> callback(slot);
        return dispatch(scope, old, &callback);
    }
};
// The referenced object kinds (not identified yet; each one is a separate callback type).
class RefKindA;                                     // RefCallback vtable 0xD396A8
class RefKindB;                                     // 0xD39718
class RefKindC;                                     // 0xD39858
class RefKindD;                                     // 0xD39874
class RefKindE;                                     // 0xD3992C
class RefKindF;                                     // 0xD39BD8
class RefKindG;                                     // 0xD39BF4
class RefKindH;                                     // resolved by 0x773B70

// Pools of fixed-size nodes (neon.h, b1C.h), with the release calls the deleting destructors use.
struct FixedPool {
    void* allocate();                               // 0xBB07B0
    void release(void* p);                          // 0xBB04E0
};
extern FixedPool* node_pool;                        // 0xF60C6C
struct NodePool {
    void* allocate();                               // 0xBB08A0
    void release(void* p);                          // 0xBB0920
};
extern NodePool* named_pool;                        // 0xF60C68

// The scene-node base (constructor 0xBA0200, destructor 0xBA07D0).
class SceneNodeBase {
public:
    SceneNodeBase(int type, int parent);            // 0xBA0200
    virtual ~SceneNodeBase();                       // 0xBA07D0
    char pad04[0x24];
    bool flag28;                                    // +0x28
    char pad29[3];
};
// The copy step every scene node runs first is known under the Animation name (0xBA0690);
// it is declared on a thin layer over the base so the node kinds below share it.
class Animation : public SceneNodeBase {
public:
    Animation(int type, int parent) : SceneNodeBase(type, parent) {}
    int node_copy_setup(int target, int context);   // 0xBA0690
    int copy_base(Animation* target, CopyContext* context)
    {
        return node_copy_setup((int)target, (int)context);
    }
};

// Nodes that carry a copy of a reference callback: a pool node with three words of state and a
// named node, each with an out-of-line base destructor and its pool's release as delete.
struct PoolNodeBase {
    PoolNodeBase(int a, int b);                     // 0xBAE700
    virtual ~PoolNodeBase();                        // 0xBAE5D0
    int state[3];
    static void* operator new(size_t) { return node_pool->allocate(); }
    static void operator delete(void* p) { node_pool->release(p); }
};
template<class T> struct RefPoolNode : PoolNodeBase {
    RefCallback<T> callback;                        // +0x10
    RefPoolNode(int a, int b, const RefCallback<T>& from) : PoolNodeBase(a, b), callback(from) {}
};
struct NamedNode {                                  // base vtable 0xD46F20
    NamedNode(int owner, const char* name);         // 0xBAE610
    virtual ~NamedNode();                           // 0xBAE670
    int pad4, owner, padC, pad10;
    static void* operator new(size_t) { return named_pool->allocate(); }
    static void operator delete(void* p) { named_pool->release(p); }
};
template<class T> struct RefNamedNode : NamedNode {
    RefCallback<T> callback;                        // +0x14
    RefNamedNode(int owner, const char* name, const RefCallback<T>& from)
        : NamedNode(owner, name), callback(from) {}
};

// The same array over plain values: the fill loop assigns instead of constructing.
template<class T> struct PodVector {
    HeapAlloc alloc;
    T* first;                                       // +0x04
    T* last;                                        // +0x08
    unsigned capacity;                              // +0x0C, in elements
    unsigned limit;                                 // +0x10, largest capacity allowed
    unsigned align;                                 // +0x14
    PodVector(Heap* heap, unsigned a)
        : alloc(heap), first(0), last(0), capacity(0), limit(~0u), align(a) {}
    ~PodVector() { set_capacity(0, ~0u); }
    unsigned size() const { return last - first; }
    int set_capacity(unsigned count, unsigned new_limit);
    int grow(unsigned extra);
    int resize(unsigned count, const T& fill)
    {
        unsigned n = size();
        if (count < n) {
            last = first + count;
        } else if (count > n) {
            if (count > capacity) {
                int result = grow(count - capacity);
                if (result)
                    return result;
            }
            for (unsigned i = 0; i < count - n; ++i) {
                *last = fill;
                ++last;
            }
        }
        return 0;
    }
};
template<class T> int PodVector<T>::grow(unsigned extra)
{
    unsigned need = capacity + extra;
    if (need > limit)
        return neon_error(12, "Max capacity limit reached. Increase capacity. size=(%d/%d), max=%d, grow=%d",
                          size(), capacity, limit, extra);
    unsigned cap = capacity + capacity / 2;
    if (cap < need)
        cap = need;
    else if (cap > limit)
        cap = limit;
    return set_capacity(cap, ~0u);
}

// NeonVector members shared by several element types (bodies as in n412/n413).
template<class T> int NeonVector<T>::grow(unsigned extra)
{
    unsigned need = capacity + extra;
    if (need > limit)
        return neon_error(12, "Max capacity limit reached. Increase capacity. size=(%d/%d), max=%d, grow=%d",
                          size(), capacity, limit, extra);
    unsigned cap = capacity + capacity / 2;
    if (cap < need)
        cap = need;
    else if (cap > limit)
        cap = limit;
    return set_capacity(cap, ~0u);
}
template<class T> int NeonVector<T>::resize(unsigned count, const T& fill)
{
    unsigned n = size();
    if (count < n) {
        T* new_last = first + count;
        destroy(new_last, last);
        last = new_last;
    } else if (count > n) {
        if (count > capacity) {
            int result = grow(count - capacity);
            if (result)
                return result;
        }
        for (unsigned i = count - n; i != 0; --i) {
            new ((void*)last) T(fill);
            ++last;
        }
    }
    return 0;
}
template<class T> int NeonVector<T>::push_back(const T& value)
{
    if (size() == capacity) {
        int result = grow(1);
        if (result)
            return result;
    }
    new ((void*)last) T(value);
    ++last;
    return 0;
}

// A scene node kind with one resolved reference, an int array and a byte array (vtable 0xD397E8,
// created by 0xAC6FB0).
class ChannelNode : public Animation {
public:
    ChannelNode(int type, int parent);              // 0xAC6330
    int copy_to(ChannelNode* target, CopyContext* context);
    int copy_once(ChannelNode* target, CopyContext* context)
    {
        int result = copy_base(target, context);
        if (result)
            return result;
        context->resolve(reinterpret_cast<int>(target), reinterpret_cast<int>(ref), &target->ref);
        target->flag28 = flag28 != 0;
        return copy_base(target, context);
    }
    RefKindH* ref;                                  // +0x2C
    PodVector<int> values;                          // +0x30
    PodVector<unsigned char> bytes;                 // +0x48
};
