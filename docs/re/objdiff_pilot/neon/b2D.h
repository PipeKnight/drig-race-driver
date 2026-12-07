// Shared declarations of the b2D matching units (0xA74DC0-0xA77F00, the physics system that owns
// the Neon world and the factories that build joints, shapes and their handles in place), written
// from the original's behaviour as these functions need them. Padding stands for fields no
// function of the batch touches. Names shared with earlier batches (b1B, b2F) are kept.
#pragma once
#include <stddef.h>
#include <new>
#include <string.h>
#include <malloc.h>
#pragma function(memcpy)    // the original calls the CRT memcpy for string storage copies

// Engine-wide helpers (as in b1A).
unsigned __stdcall neon_strlen(const char* text);                  // 0xA66860: 0 for a null pointer
int __stdcall neon_strncmp(const char* a, const char* b, unsigned n); // 0xA667A0
int neon_error(int code, const char* format, ...);                 // 0xA67190


struct SimDesc;                      // creation parameters of the world

// The engine heap behind a creation context (as in b1B).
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

// Creates a world subsystem on the context's heap, 16-byte aligned (as in b1B).
template<class T> T* create_subsystem(const SimDesc* const& desc, Context* ctx)
{
    return new (ctx, 16) T(desc);
}

// Physics object wrappers (as in b1B / n22).
class PhysObject {
public:
    virtual ~PhysObject();           // 0xA7E1A0
};
class PhysBodyHandle : public PhysObject {
public:
    char pad4[0x10];
    virtual ~PhysBodyHandle();       // 0xA6A1C0
};

struct SimListener {
    virtual ~SimListener();
    char pad4[0x30];
    SimListener* next;               // +0x34
    char pad38[0x18];
    PhysObject* owner;               // +0x50 wrapper that owns the listener, if any
};
struct SimBody {
    char pad0[0x424];
    PhysObject* owner;               // +0x424 wrapper that owns the body, if any
    void detach();                   // 0xB0F8A0
};
struct SimJoint {
    char pad0[0x50];
    PhysObject* owner;               // +0x50 wrapper that owns the joint, if any
    void detach();                   // 0xB3B840
};

// The Neon world (b1B layout, only what this batch touches); 0x800 bytes.
struct SimWorld {
    char pad0[0x1C];
    SimListener* listeners;          // +0x1C
    int pad20;
    SimBody* bodies;                 // +0x24
    char pad28[0xC];
    SimJoint* joints;                // +0x34
    char pad38[0x7C8];
    SimWorld(const SimDesc* desc);   // 0xAD8BA0
    ~SimWorld() { shutdown(); }
    void shutdown();                 // 0xAD8240
};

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
// A thread-safe pool of fixed-size blocks (as in b1B).
struct JointPool {
    void* memory;                    // +0x00
    void* free_list;                 // +0x04
    unsigned block_size;             // +0x08
    unsigned capacity;               // +0x0C
    unsigned used;                   // +0x10
    int header;                      // +0x14
    Heap* allocator;                 // +0x18
    CritSec lock;                    // +0x1C
    ~JointPool();                    // 0xAD92A0
};

// The game-side physics system: the world, its pools and the heaps they come from.
struct PhysicsSystem {
    void* scratch;                   // +0x00
    SimWorld* world;                 // +0x04
    char pad08[0x10];
    Heap* allocator;                 // +0x18 heap of the world and the scratch block
    Heap* pool_allocator;            // +0x1C heap of the pools
    JointPool* pools[4];             // +0x20
    ~PhysicsSystem();                // 0xA74DC0
    void release_pool(JointPool*& pool)
    {
        if (JointPool* p = pool) {
            p->~JointPool();
            pool_allocator->free(p);
            pool = 0;
        }
    }
};

// In-place construction on a running cursor: each object starts on a 16-byte boundary.
template<class T> inline void advance_cursor(void*& cursor)
{
    cursor = (void*)(((size_t)cursor + sizeof(T) + 15) & ~(size_t)15);
}
template<class T, class A> T* construct_at(const A& a, void*& cursor)
{
    T* object = new (cursor) T(a);
    advance_cursor<T>(cursor);
    return object;
}
template<class T, class A, class B> T* construct_at(const A& a, const B& b, void*& cursor)
{
    T* object = new (cursor) T(a, b);
    advance_cursor<T>(cursor);
    return object;
}

// Simulation objects built from their descriptors; all share the base initializer 0xABC7D0.
struct SimObject {
    char pad0[0x240];
};
struct SpringJointDesc;
struct SpringJoint : SimObject {
    char pad240[0x10];
    SpringJoint(const SpringJointDesc* desc);  // 0x00B3BF30
};
struct Joint0Desc;
struct Joint0 : SimObject {
    char pad240[0x10];
    Joint0(const Joint0Desc* desc);            // 0x00B3D450
};
struct MeshShapeDesc;
struct MeshShape : SimObject {
    char pad240[0x10];
    MeshShape(const MeshShapeDesc* desc);      // 0x00B460F0
};
struct CapsuleShapeDesc;
struct CapsuleShape : SimObject {
    char pad240[0x10];
    CapsuleShape(const CapsuleShapeDesc* desc); // 0x00B46180
};
struct UniversalJointDesc;
struct UniversalJoint : SimObject {
    char pad240[0x20];
    UniversalJoint(const UniversalJointDesc* desc); // 0x00B48AA0
};
struct FixedJointDesc;
struct FixedJoint : SimObject {
    char pad240[0x10];
    FixedJoint(const FixedJointDesc* desc);    // 0x00B4A560
};
struct SliderJointDesc;
struct SliderJoint : SimObject {
    char pad240[0x20];
    SliderJoint(const SliderJointDesc* desc);  // 0x00B4B470
};
struct BallJointDesc;
struct BallJoint : SimObject {
    char pad240[0x50];
    BallJoint(const BallJointDesc* desc);      // 0x00B53580
};
struct HingeJointDesc;
struct HingeJoint : SimObject {
    char pad240[0x50];
    HingeJoint(const HingeJointDesc* desc);    // 0x00B55D10
};
struct Joint2Desc;
struct Joint2 : SimObject {
    char pad240[0x10];
    Joint2(const Joint2Desc* desc);            // 0x00B578E0
};
struct Joint10Desc;
struct Joint10 : SimObject {
    char pad240[0x30];
    Joint10(const Joint10Desc* desc);          // 0x00B1B0C0
};
struct PackedShapeDesc;
struct PackedShape : SimObject {
    char pad240[0x70];
    PackedShape(const PackedShapeDesc* desc);  // 0x00B1F900
};
struct ConstraintDesc;
struct Constraint : SimObject {
    char pad240[0xF0];
    Constraint(const ConstraintDesc* desc);    // 0x00AEFEB0
};

// The public wrappers over those objects: PhysBodyHandle(object, scene) plus the object pointer.
struct PhysScene;
class SpringJointHandle : public PhysBodyHandle {
public:
    SpringJoint* object;                      // +0x14
    SpringJointHandle(SpringJoint* object, PhysScene* scene); // 0x00B36970
};
class MeshShapeHandle : public PhysBodyHandle {
public:
    MeshShape* object;                      // +0x14
    MeshShapeHandle(MeshShape* object, PhysScene* scene); // 0x00B23D70
};
class HeapShapeSet : public PhysBodyHandle {
public:
    CapsuleShape* object;                      // +0x14
    HeapShapeSet(CapsuleShape* object, PhysScene* scene); // 0x00B36680
};
class UniversalJointHandle : public PhysBodyHandle {
public:
    UniversalJoint* object;                      // +0x14
    UniversalJointHandle(UniversalJoint* object, PhysScene* scene); // 0x00B36780
};
class FixedJointHandle : public PhysBodyHandle {
public:
    FixedJoint* object;                      // +0x14
    FixedJointHandle(FixedJoint* object, PhysScene* scene); // 0x00B36870
};
class SliderJointHandle : public PhysBodyHandle {
public:
    SliderJoint* object;                      // +0x14
    SliderJointHandle(SliderJoint* object, PhysScene* scene); // 0x00B36580
};
class BallJointHandle : public PhysBodyHandle {
public:
    BallJoint* object;                      // +0x14
    BallJointHandle(BallJoint* object, PhysScene* scene); // 0x00B36240
};
class HingeJointHandle : public PhysBodyHandle {
public:
    HingeJoint* object;                      // +0x14
    HingeJointHandle(HingeJoint* object, PhysScene* scene); // 0x00B36480
};
// Kind is the type the handle reports (as in b1B): 0 (0xAD93E0), 2 (0xAD9520), 10 (0xAD9690),
// 11 (0xAD9720).
template<int Kind> class JointHandle : public PhysBodyHandle {
public:
    SimObject* joint;                // +0x14
    JointHandle(SimObject* joint, PhysScene* scene);
};
// A 0x20-byte wrapper of a constraint (base 0xAD90F0).
class ConstraintHandle {
public:
    char pad[0x20];
    ConstraintHandle(Constraint* constraint, PhysScene* scene);   // 0xA7E1C0
};

// The file system's devices: named mount points kept in a singly linked list.
struct FileRequest;
struct FileOperation;
struct OpRef;
struct DeviceDriver {
    virtual void v00();
    virtual int start(FileRequest* request, int arg);              // slot 1
    virtual int cancel_all(int request);                           // slot 2: 0 or 0x24 when fine
    virtual int start_storage(FileRequest* request, int arg);      // slot 3
    virtual void v04(); virtual void v05(); virtual void v06(); virtual void v07(); virtual void v08();
    virtual int read(OpRef& file, int a, int b, int c, int d, int e, int f, OpRef& op, int timeout);  // slot 9
    virtual void v10();
    virtual int write(const char* path, int* buffer, int a, int b, int c, OpRef& op, int timeout);  // slot 11
    virtual void v12(); virtual void v13(); virtual void v14(); virtual void v15();
    virtual int close(OpRef& file, OpRef& op, int timeout);       // slot 16
};

// Operations are reference counted; the counts and pointers change under one global lock.
extern "C" __declspec(dllimport) long __stdcall InterlockedIncrement(long volatile* value);
extern CritSec g_ref_lock;           // 0xE5911C
struct OpRef {
    FileOperation* op;
    inline OpRef(FileOperation* p = 0);
    inline OpRef(const OpRef& other);
    ~OpRef();                        // 0x468EA0: drops the reference
    bool operator!=(const OpRef& other) const { return op != other.op; }
    bool operator==(const OpRef& other) const { return op == other.op; }
    FileOperation* operator->() const { return op; }
};
inline void* operator new(size_t size, Heap* const& heap) { return heap->alloc(size, 1); }
inline void operator delete(void* p, Heap* const& heap) { heap->free(p); }
struct FileOperation {
    char pad00[4];
    long refs;                       // +0x04
    Heap* heap;                      // +0x08
    DeviceDriver* driver;            // +0x0C
    char pad10[0x28];
    FileOperation(DeviceDriver* driver, Heap* const& heap, int timeout, OpRef parent);   // 0xA7C4E0
    void finish(int status, int a, int b);                         // 0x8BA780
};
inline OpRef::OpRef(FileOperation* p) : op(0)
{
    g_ref_lock.enter();
    op = p;
    if (p)
        InterlockedIncrement(&p->refs);
    g_ref_lock.leave();
}
inline OpRef::OpRef(const OpRef& other) : op(0)
{
    g_ref_lock.enter();
    op = other.op;
    if (op)
        InterlockedIncrement(&op->refs);
    g_ref_lock.leave();
}
struct FileRequest {
    FileOperation* operation;        // +0x00
};
struct FileDevice {
    DeviceDriver* driver;            // +0x00
    int pad04;
    char* name;                      // +0x08
    char pad0C[0x10C];
    FileDevice* next;                // +0x118
};
// Fixed-capacity strings (TextBuf as in b1A; NameString as in n27 with its inline storage).
bool __stdcall str_copy(char* dst, const char* src, int capacity);   // 0xA66940
bool __stdcall str_append(char* dst, const char* src, int capacity); // 0xA668D0
struct TextBuf {
    int capacity;
    char* text;                      // +4
    int trim_front(unsigned count);  // 0xA67550
    TextBuf& operator=(const TextBuf& other) { str_copy(text, other.text, capacity); return *this; }
};
struct NameString : TextBuf {
    char storage[0x104];             // +8
    NameString(const char* s) { capacity = sizeof storage; text = storage; str_copy(text, s, capacity); }
    void assign(const NameString& other);   // 0x5E17E0
};
// One path component while a path is normalised, allocated on the stack.
struct PathToken {
    char name[0x104];
    PathToken* next;                 // +0x104
    PathToken* prev;                 // +0x108
};
// A mount point: a name prefix and the device behind it.
struct FileMount {
    DeviceDriver* device;            // +0x00
    int pad04;
    char* name;                      // +0x08
    char pad0C[0x108];
    bool writable;                   // +0x114 (interpretation)
    bool read_only;                  // +0x115 (interpretation)
    char pad116[6];
    FileMount* next;                 // +0x11C
};
struct FileSystem {
    char pad00[0x80];
    FileDevice* devices;             // +0x80
    FileMount* mounts;               // +0x84
    char pad88[0xC];
    Heap op_heap;                    // +0x94: operations are allocated here
    char pad98[0xEC];
    NameString current_dir;          // +0x184
    bool check_alignment;            // +0x290
    char pad291[3];
    CritSec lock;                    // +0x294
    int alignment;                   // +0x2AC
    int normalize(const char* path, NameString* out, bool allow_wildcards);   // 0xA76220
    FileMount* find_mount(FileMount* after, const char* path, NameString* out, bool allow_wildcards); // 0xA76500
    int change_dir(const char* path, int unused);     // 0xA765F0
    OpRef close(OpRef file, int unused);              // 0xA76CE0
    OpRef read(OpRef file, int a, int b, int c, int d, int e, int f, int unused); // 0xA776A0
    OpRef write(const char* path, int* buffer, int a, int b, int c, int unused); // 0xA77F00
    int cancel_all(int request);     // 0xA76000
    int start(FileRequest* request, int arg);          // 0xA76100
    int start_storage(FileRequest* request, int arg);  // 0xA76190
};
bool __stdcall is_valid_path(const char* path, bool allow_wildcards);        // 0xA75F60
FileDevice* __stdcall find_device(FileDevice* after, FileDevice* pattern);   // 0xA760A0
