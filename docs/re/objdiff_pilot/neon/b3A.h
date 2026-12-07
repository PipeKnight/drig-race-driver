// Shared declarations of the b3A matching units (0xAA2AA0-0xAAECE0), written from the original's
// behaviour as these functions need them. Padding stands for fields no function of the batch
// touches. Names shared with earlier batches (b1A, b1B, b2A, b2D) are kept.
#pragma once
#define _SECURE_SCL 0
#include <stddef.h>
#include <new>
#include <string.h>
#include <set>
#include <map>
#include <vector>
#include <deque>
#include <memory>
#pragma function(memcpy)    // the original calls the CRT memcpy for string storage copies

// Kernel32 imports (no Windows SDK in the toolchain).
extern "C" __declspec(dllimport) long __stdcall InterlockedIncrement(long volatile* value);
extern "C" __declspec(dllimport) long __stdcall InterlockedDecrement(long volatile* value);
extern "C" __declspec(dllimport) unsigned long __stdcall GetCurrentThreadId();
extern "C" __declspec(dllimport) int __stdcall CloseHandle(void* handle);

// Critical-section wrapper (as in b1A; Enter/Leave thunks 0xA66680/0xA66690).
struct CritSec {
    char cs[0x18];                   // CRITICAL_SECTION
    void enter();
    void leave();
};
// Holds a critical section for the lifetime of a scope.
struct ScopedLock {
    CritSec* cs;
    explicit ScopedLock(CritSec* c) : cs(c) { cs->enter(); }
    ~ScopedLock() { cs->leave(); }
};

// The engine heap behind the STL allocators (as in b1B).
struct Heap {
    virtual void v0();
    virtual void v1();
    virtual void* alloc(size_t size, int align);     // slot 2
    virtual void v3();
    virtual void free(void* p);                      // slot 4
};

// An STL allocator over an engine heap; a null heap allocates nothing and frees nothing (b1B).
template<class T> struct HeapAllocator {
    typedef T value_type;
    typedef T* pointer;
    typedef T& reference;
    typedef const T* const_pointer;
    typedef const T& const_reference;
    typedef size_t size_type;
    typedef ptrdiff_t difference_type;
    template<class U> struct rebind { typedef HeapAllocator<U> other; };
    Heap* heap;
    HeapAllocator() : heap(0) {}
    template<class U> HeapAllocator(const HeapAllocator<U>& o) : heap(o.heap) {}
    pointer address(reference x) const { return &x; }
    const_pointer address(const_reference x) const { return &x; }
    pointer allocate(size_type n)
    {
        bool usable = heap != 0;
        return usable ? (pointer)heap->alloc(n * sizeof(T), 1) : 0;
    }
    pointer allocate(size_type n, const void*) { return allocate(n); }
    void deallocate(pointer p, size_type) { if (heap) heap->free(p); }
    void construct(pointer p, const T& v) { new ((void*)p) T(v); }
    void destroy(pointer p) { p->~T(); }
    size_type max_size() const { size_type n = (size_type)(-1) / sizeof(T); return 0 < n ? n : 1; }
};
template<class T, class U> bool operator==(const HeapAllocator<T>&, const HeapAllocator<U>&) { return true; }
template<class T, class U> bool operator!=(const HeapAllocator<T>&, const HeapAllocator<U>&) { return false; }

// Reference-counted engine objects: the count sits after the vptr and slot 1 destroys the
// object when the last reference goes. All counted pointers change under one global lock.
struct SharedObject {
    virtual void v0();
    virtual void destroy();          // slot 1
    long refs;                       // +0x04
};
extern CritSec g_shared_lock;        // 0xE58C3C
struct SharedRef {
    SharedObject* p;
    SharedRef(const SharedRef& other) : p(0)
    {
        g_shared_lock.enter();
        p = other.p;
        if (p)
            InterlockedIncrement(&p->refs);
        g_shared_lock.leave();
    }
    ~SharedRef();                    // 0x67CF70: drops the reference
    SharedRef& operator=(const SharedRef& other);   // 0xAA2AA0
    SharedRef& operator=(SharedObject* q);          // 0xAA2B40
};
inline bool operator<(const SharedRef& a, const SharedRef& b) { return a.p < b.p; }
typedef std::set<SharedRef, std::less<SharedRef>, HeapAllocator<SharedRef> > SharedSet;

// A packed 8-bit RGBA colour (red in the low byte).
inline int clamp_channel(int v)
{
    return v < 0 ? 0 : (v > 255 ? 255 : v);
}
struct Colour32 {
    unsigned value;
    int red() const { return value & 0xFF; }
    int green() const { return (value >> 8) & 0xFF; }
    int blue() const { return (value >> 16) & 0xFF; }
    int alpha() const { return value >> 24; }
    // Stores the four channels, each clamped to 0-255.
    __forceinline void set(int r, int g, int b, int a)
    {
        r = clamp_channel(r);
        g = clamp_channel(g);
        b = clamp_channel(b);
        a = clamp_channel(a);
        value = (unsigned char)r | ((unsigned char)g << 8) | ((unsigned char)b << 16) | (a << 24);
    }
    void add(int dr, int dg, int db, int da);       // 0xAA4D20
};

// Synchronisation sub-objects of a worker that may be driven from another thread.
struct SyncSignal {
    virtual void v0(); virtual void v1(); virtual void v2(); virtual void v3(); virtual void v4();
    virtual void signal(int state);
    int handle;
};
struct SyncWait {
    virtual void v0();
    virtual int wait(int timeout);    // 0 when signalled
    int handle;
};
struct SyncRelease {
    virtual void v0(); virtual void v1(); virtual void v2(); virtual void v3(); virtual void v4();
    virtual void release();
    int handle;
};
struct ThreadedWorker {
    virtual void v0(); virtual void v1(); virtual void v2(); virtual void v3(); virtual void v4();
    virtual void v5(); virtual void v6(); virtual void v7(); virtual void v8(); virtual void v9();
    virtual void v10(); virtual void v11(); virtual void v12(); virtual void v13(); virtual void v14();
    virtual void v15(); virtual void v16(); virtual void v17(); virtual void v18();
    virtual void on_signalled();      // slot 19
    char pad[0x1B8 - 4];
    SyncSignal request;               // +0x1B8
    SyncWait done;                    // +0x1C0
    SyncRelease busy;                 // +0x1C8
    unsigned long thread_id;          // +0x1D0
    bool wait_for(int timeout);       // 0xAA5740
};

// Reference-counted operation handle (same layout as b2D.h; kept here so b3A.h stands alone).
extern CritSec g_ref_lock;           // 0xE5911C
struct FileOperation {
    void* vtable;
    long refs;                       // +0x04
    void finish(int status, int a, int b);   // 0x8BA780
};
struct OpRef {
    FileOperation* op;
    OpRef() : op(0) {}
    OpRef(const OpRef& other) : op(0)
    {
        g_ref_lock.enter();
        op = other.op;
        if (op)
            InterlockedIncrement(&op->refs);
        g_ref_lock.leave();
    }
    ~OpRef();                        // 0x468EA0
    OpRef& operator=(const OpRef& other);   // 0x46A500
};
// An operation paired with the shared object it works on.
struct OpBinding {
    OpRef op;                        // +0
    SharedRef target;                // +4
    OpBinding(const OpBinding& other);    // 0xAA5AB0
    OpBinding(OpRef op, SharedRef target);  // 0xAA6690
};

// Fixed-capacity strings: a capacity and a pointer, then (in the sized form) the buffer.
bool __stdcall str_copy(char* dst, const char* src, int capacity);   // 0xA66940
struct StrBase {
    int capacity;                    // +0
    char* data;                      // +4
    const char* c_str() const { return data; }
    // Points at a caller-owned buffer and copies src into it.
    StrBase(int cap, char* buffer, const char* src) : capacity(cap), data(buffer)
    {
        str_copy(buffer, src, cap);
    }
    StrBase& operator=(const StrBase& other)
    {
        str_copy(data, other.data, capacity);
        return *this;
    }
};
template<int N> struct FixedStr : StrBase {
    char buf[N];
    FixedStr() : StrBase(N, buf, 0) {}
    FixedStr(const char* s) : StrBase(N, buf, s) {}
    FixedStr(const FixedStr& other) : StrBase(N, buf, other.data) {}
};
// Polymorphic root with an out-of-line destructor.
struct Named {
    virtual ~Named();
};
// A shared object with a name (0xD35564 vtable).
struct NamedShared : Named {
    virtual ~NamedShared();
    SharedRef target;                // +0x04
    FixedStr<0x104> name;            // +0x08
    NamedShared(SharedRef target, const StrBase& name);   // 0xAA6090
};

// Open operations and the system handle each one holds; nodes come from a Heap.
inline bool operator<(const OpRef& a, const OpRef& b) { return a.op < b.op; }
typedef std::map<OpRef, void*, std::less<OpRef>, HeapAllocator<std::pair<const OpRef, void*> > > OpMap;
struct OpTracker {
    char pad[0x114];
    OpMap open;                      // +0x114
    int close(const OpRef& op, int unused);   // 0xAAA620
};

// Placement allocation from a Heap held by reference (the unwind path frees through the same reference).
inline void* operator new(size_t size, Heap* const& heap) { return heap->alloc(size, 1); }
inline void operator delete(void* p, Heap* const& heap) { heap->free(p); }
struct HeapOwner {
    void* vtable;
    Heap* heap;                      // +0x04
    Heap* const& get_heap() const { return heap; }
};
// A 0x138-byte worker made for an owner, from the owner's heap.
struct OwnedWorker {
    char body[0x138];
    OwnedWorker(HeapOwner* owner);   // 0xAA9240
};
struct OwnedWorkerFactory {
    OwnedWorker* create(HeapOwner* owner);   // 0xAAC310
};

// A queued request: an operation, a path and the operation to answer.
// The meaning of most argument fields is unknown; they are named by offset.
// The 64-bit fields sit on 4-byte boundaries (+0x134), so the struct is 4-byte packed.
#pragma pack(push, 4)
struct QueuedRequest {
    int kind;                        // +0x000
    OpRef op;                        // +0x004
    FixedStr<0x104> path;            // +0x008
    int field114;                    // +0x114
    int field118;                    // +0x118
    int field11c;                    // +0x11C
    int field120;                    // +0x120
    int field124;                    // +0x124
    __int64 field128;                // +0x128
    int field130;                    // +0x130
    __int64 position;                // +0x134
    bool flag13c;                    // +0x13C
    OpRef reply;                     // +0x140
    int status;                      // +0x144
    int field148;                    // +0x148
    int field14c;                    // +0x14C
    int field150;                    // +0x150
    int field154;                    // +0x154
    int field158;                    // +0x158
    int field15c;                    // +0x15C
    int field160;                    // +0x160
    bool done;                       // +0x164
    QueuedRequest();                 // 0xAAC970
    QueuedRequest(const QueuedRequest& other);   // 0xAAD740
    void set_kind0(const char* name, int a, const OpRef& r);      // 0xAACA40
    void set_kind1(const char* name, const OpRef& r);             // 0xAACB30
    void set_kind2(const char* name, int a, const OpRef& r);      // 0xAACBB0
    void set_kind3(const char* name, const OpRef& r);             // 0xAACCA0
    void set_kind4(const char* name, const __int64& pos, __int64 a, int b, bool flag, const OpRef& r);  // 0xAACD20
    void get_kind4(FixedStr<0x104>& name, __int64* pos, __int64* a, int* b, bool* flag, OpRef& r);      // 0xAACDF0
    void get_kind_status(FixedStr<0x104>& name, int* st, int* a, int* b, int* c, __int64* d, int* e, int* f, OpRef& r);  // 0xAAD030
    void set_kind7(const char* name, const __int64& pos, int a, bool flag, const OpRef& r);  // 0xAAD0E0
    void get_kind7(FixedStr<0x104>& name, __int64* pos, int* a, bool* flag, OpRef& r);       // 0xAAD190
    void set_kind9(const char* name, int a, int b, const OpRef& r);      // 0xAAD270
    void set_kind10(const char* name, const OpRef& r);                   // 0xAAD360
    void set_kind11(const char* name, int a, int b, int c, const OpRef& r);  // 0xAAD430
    void set_kind12(const char* name, int a, const OpRef& r);            // 0xAAD540
    void set_kind13(const char* name, int a, const OpRef& r);            // 0xAAD630
};
#pragma pack(pop)
typedef std::deque<QueuedRequest, HeapAllocator<QueuedRequest> > RequestQueue;

// A client that queues requests and hands itself to the task manager as a job.
struct Job {
    virtual void run();
};
struct TaskManager {
    void dispatch(Job* job);         // 0xA7D710 (job dispatch, docs/CAR_MANAGER.md)
};
struct RequestClientBase {
    virtual ~RequestClientBase();
};
struct RequestClient : RequestClientBase, Job {
    char pad8[0x10C];
    TaskManager* tasks;              // +0x114
    CritSec lock;                    // +0x118
    int pad130;
    RequestQueue queue;              // +0x134
    void post_kind10(const char* name, const OpRef& r, int unused);   // 0xAAECE0
};
