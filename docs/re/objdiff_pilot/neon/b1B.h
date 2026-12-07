// Shared declarations of the b1B batch of the objdiff 5% push (docs/re/OBJDIFF_PILOT.md):
// the Neon physical world around 0xAD8000-0xADC000, written from the original's behaviour.
// Padding stands for fields no function of the batch touches.
#pragma once
#include <stdlib.h>
#include "neon.h"

struct SimDesc;                      // creation parameters of the world

// 0xA7D530: waits for a set of handles (WaitForMultipleObjects wrapper).
int __stdcall wait_for_handles(void** handles, int count, int timeout, int wait_all, int alertable);

// A fixed set of waitable handles.
struct HandleSet {
    void* handles[32];
    unsigned count;                  // +0x80
    void wait_all() { wait_for_handles(handles, count, -1, 1, 0); }
    int remove(void* handle);        // 0xAD8ED0
};

// The engine heap behind a creation context (as in n35).
struct Heap {
    virtual void v0();
    virtual void v1();
    virtual void* alloc(size_t size, int align);     // slot 2
    virtual void v3();
    virtual void free(void* p);                      // slot 4
};
struct Context {
    Heap* heap;
};
inline void* operator new(size_t size, Context* ctx, int align) { return ctx->heap->alloc(size, align); }
void operator delete(void* p, Context* ctx, int align);   // 0xA66E50

// Creates a world subsystem on the context's heap, 16-byte aligned.
template<class T> T* create_subsystem(const SimDesc* const& desc, Context* ctx)
{
    return new (ctx, 16) T(desc);
}

// A Win32 event handle owned by an object (destructor 0xA6FE20 closes it).
struct WaitEvent {
    void* handle;                    // +0x04, -1 when none
    int pad8;
    WaitEvent();
    virtual ~WaitEvent();
};
struct TaskBase {                    // vtable 0xCEF2A8
    virtual ~TaskBase() {}
};
// A worker job; its event (+0x08) is what the handle set waits on.
struct WorkerTask : TaskBase {
    int pad4;
    WaitEvent event;                 // +0x08
    WorkerTask();
    static void operator delete(void* p) { free(p); }
};

struct SimShape {
    char pad0[0xE0];
    SimShape* next;                  // +0xE0
    char padE4[0x14D];
    bool cursor_mark;                // +0x231 shape currently visited by the round robin
};

struct SimBody {
    char pad0[0x2FC];
    SimBody* island_next;            // +0x2FC
    char pad300[0x10];
    SimBody* next;                   // +0x310
    char pad314[0x14];
    SimShape* shapes;                // +0x328
    char pad32C[0xE9];
    bool pose_dirty;                 // +0x415
    void publish_pose();             // 0xB13720
    void detach();                   // 0xB0F8A0
};

// An object attached to an island with an optional activity callback.
struct IslandMember {
    char pad0[0xF];
    bool disabled;                   // +0x0F
    IslandMember* next;              // +0x10
    char pad14[0x3C];
    void* user;                      // +0x50
    char pad54[0x200];
    void (*on_active)(void* user);   // +0x254
    int pad258;
    int mode;                        // +0x25C
    char pad260[0x7E];
    bool notify;                     // +0x2DE
};
struct Island {
    IslandMember* members;           // +0x00
    int pad4;
    SimBody* bodies;                 // +0x08 linked through island_next
    int padC;
    Island* next;                    // +0x10
    char pad14[0x1C];
    int status;                      // +0x30: 1 asleep, 2 out of range
    void sleep();                    // 0xB24D70
    void park();                     // 0xB24DF0
};

struct SimWorker { virtual ~SimWorker(); };
struct SimListener {
    virtual ~SimListener();
    char pad4[0x30];
    SimListener* next;               // +0x34
};
struct SimJoint {
    int pad0, pad4;
    SimJoint* next;                  // +0x08
    void detach();                   // 0xB3B840
};
struct SimSolver {
    char pad[0xF0];
    SimSolver(const SimDesc* desc);                  // 0xB384F0
    ~SimSolver();                                    // 0xB36E80
};
struct SimBroadphase {
    char pad[0x14];
    SimBroadphase(const SimDesc* desc);              // 0xB3B0A0
    ~SimBroadphase();                                // 0xB3B3D0
};
struct SimGeometry;
struct SimStepStats { int counts[4]; };
// The contact producer of the world.
struct SimContacts {
    char pad[0xC30];
    SimContacts(const SimDesc* desc);                // 0xB18E70
    ~SimContacts();                                  // 0xB18810
    void begin_step();                               // 0xB169E0
    void collide_dynamic(SimGeometry* geometry);     // 0xB18E20
    void collide_fixed(SimGeometry* geometry);       // 0xB18300
    void advance(SimStepStats* stats);               // 0xB184F0
};

struct SimWorld {
    SimSolver* solver;               // +0x00
    unsigned worker_count;           // +0x04
    void** scratch;                  // +0x08 one buffer per second-group worker
    unsigned scratch_count;          // +0x0C
    SimWorker** workers;             // +0x10
    SimBroadphase* broadphase;       // +0x14
    SimContacts* contacts;           // +0x18
    SimListener* listeners;          // +0x1C
    int pad20;
    SimBody* bodies;                 // +0x24
    SimBody* body_cursor;            // +0x28
    SimBody* shape_body;             // +0x2C body owning shape_cursor
    SimShape* shape_cursor;          // +0x30
    SimJoint* joints;                // +0x34
    int pad38;
    SimGeometry* geometry[5];        // +0x3C
    Island* islands;                 // +0x50
    void* island_buffer;             // +0x54
    int pad58, pad5C;
    int geometry_index;              // +0x60
    char pad64[0x24];
    IAllocator* allocator;           // +0x88
    char pad8c[8];
    bool threaded_a;                 // +0x94
    bool threaded_b;                 // +0x95
    char pad96[6];
    int active_a;                    // +0x9C
    WorkerTask* tasks_a;             // +0xA0
    HandleSet events_a;              // +0xA4
    char pad128[0x5D4];
    int active_b;                    // +0x6FC
    WorkerTask* tasks_b;             // +0x700
    HandleSet events_b;              // +0x704
    char pad788[0x3C];
    int phase;                       // +0x7C4 step stage, 0 when idle
    int pad7C8;
    SimStepStats stats;              // +0x7CC

    void select_shape_body(SimBody* body)
    {
        shape_cursor = 0;
        shape_body = body;
        if (body)
            shape_cursor = body->shapes;
    }
    template<class T> void destroy(T* p)
    {
        if (p) {
            p->~T();
            allocator->free(p);
        }
    }
    template<class T> void release(T*& p)
    {
        if (p) {
            T* q = p;
            q->~T();
            allocator->free(q);
            p = 0;
        }
    }
    void advance_cursors();          // 0xAD8070
    void finish_islands();           // 0xAD8130
    void shutdown();                 // 0xAD8240
    void integrate();                // 0xAD7110
    void step_stage();               // 0xAD8A40
};

// A user-data owner attached to a body or a contact side.
struct SimOwner {
    char pad0[0x50];
    void* user;                      // +0x50
};
struct ContactBody {
    char pad0[0x324];
    SimOwner* owner;                 // +0x324
};
// Anything that reports the body it belongs to (getter 0xA69340, shared by several classes).
struct BodyRef {
    ContactBody* body() const;
};
struct ContactSides {
    int pad0;
    ContactBody* body_a;             // +0x04
    ContactBody* body_b;             // +0x08
    bool b_fixed;                    // +0x0C side b is fixed geometry
    char pad0D[0x2F];
    SimOwner* owner_a;               // +0x3C
    int pad40;
    SimOwner* owner_b;               // +0x44
    ContactBody* dynamic_b() const { return !b_fixed ? body_b : 0; }
};
struct ContactView {
    int pad0, pad4;
    ContactSides* sides;             // +0x08
    void* user_for(BodyRef* ref);    // 0xAD91A0
};

// 0xAD6670: rounds value up to a multiple of align (unchanged for align 0).
unsigned align_up(unsigned value, unsigned align);

// A critical section wrapper (all out of line).
struct CriticalSection {
    char cs[0x18];
    CriticalSection();               // 0xA66660
    ~CriticalSection();              // 0xA66670
    void enter();                    // 0xA66680
    void leave();                    // 0xA66690
};
// A thread-safe pool of fixed-size blocks carved from one allocation.
struct JointPool {
    struct Block { void* link; };    // free-list link, then the owning pool once handed out
    void* memory;                    // +0x00
    Block* free_list;                // +0x04
    unsigned block_size;             // +0x08
    unsigned capacity;               // +0x0C
    unsigned used;                   // +0x10
    int header;                      // +0x14 bytes before the user part of a block
    Heap* allocator;                 // +0x18
    CriticalSection lock;            // +0x1C
    JointPool(Context* ctx, unsigned count, unsigned size, unsigned align); // 0xAD9300
    ~JointPool();                   // 0xAD92A0
    void* allocate();                // 0xAD9220
    bool remove_joint(void* block);  // 0xAD9260: returns a block to the pool
};

// Physics object wrappers (as in n22).
class PhysObject {
public:
    virtual ~PhysObject();           // 0xA7E1A0
};
class PhysBodyHandle : public PhysObject {
public:
    char pad4[0x10];
    virtual ~PhysBodyHandle();       // 0xA6A1C0
};

struct JointOwner {
    char pad0[0x28];
    JointPool* pool;                 // +0x28
};
struct JointSpace {
    char pad0[0x98];
    JointOwner* owner;               // +0x98
};
// A solver joint, placed in its owner's pool.
struct JointBase {
    virtual ~JointBase();
    char pad4[0xC8];
    JointSpace* space;               // +0xCC
};
// The public wrapper of a joint; Kind is the joint type it reports (0, 2, 10, 11 seen).
template<int Kind> class JointHandle : public PhysBodyHandle {
public:
    JointBase* joint;                // +0x14
    virtual ~JointHandle()
    {
        JointSpace* space = joint->space;
        if (JointOwner* owner = space->owner)
            owner->pool->remove_joint(joint);
        joint->~JointBase();
    }
    virtual int kind() const { return Kind; }
};

// An STL allocator over an engine heap; a null heap allocates nothing and frees nothing.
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
    pointer allocate(size_type n) { return heap ? (pointer)heap->alloc(n * sizeof(T), 1) : 0; }
    pointer allocate(size_type n, const void*) { return allocate(n); }
    void deallocate(pointer p, size_type) { if (heap) heap->free(p); }
    void construct(pointer p, const T& v) { new ((void*)p) T(v); }
    void destroy(pointer p) { p->~T(); }
    size_type max_size() const { size_type n = (size_type)(-1) / sizeof(T); return 0 < n ? n : 1; }
};
template<class T, class U> bool operator==(const HeapAllocator<T>&, const HeapAllocator<U>&) { return true; }
template<class T, class U> bool operator!=(const HeapAllocator<T>&, const HeapAllocator<U>&) { return false; }

// Input bindings: a device and axis name resolved through three global registries.
int __stdcall str_compare(const char* a, const char* b);      // 0xA66720: strcmp
void __stdcall str_copy(char* dst, const char* src, int capacity); // 0xA66940
extern const char* g_unmapped_name;                           // 0xE5220C: "unmapped"
bool __stdcall registry0_flag(const char* name);              // 0xAFD8E0
int __stdcall registry0_slot(const char* name, bool flag);    // 0xAFD920
int __stdcall registry1_slot(const char* name);               // 0xAFD440
int __stdcall registry2_slot(const char* name);               // 0xAFCFA0

// A counting scope (0xA94820 / 0xA948B0); the count starts at zero.
struct CountScope {
    int count;
    int link;
    CountScope();
    ~CountScope();
};

struct BindingInfo {
    int pad0;
    char* device_name;               // +0x04, 0x40 chars
};

struct InputBinding {
    int pad0;
    int slot;                        // +0x04
    int kind;                        // +0x08: registry 0..2, 3 when none
    BindingInfo* info;               // +0x0C
    char pad10[0x20];
    bool flag;                       // +0x30
    void classify(int* slot, int* kind, const char* name, bool flag); // 0xADA200
    int bind(const char* device, const char* axis);                   // 0xADA2D0
};

