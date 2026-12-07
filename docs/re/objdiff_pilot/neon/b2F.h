// Shared declarations of the b2F matching units (0xB34000-0xB38000, Neon physics wrappers),
// written from the original's behaviour as these functions need them.
#pragma once
#include <stddef.h>
#include <new>

// A pool of joint records; release returns nonzero when the record belonged to it (0xAD9260).
struct JointPool {
    bool remove_joint(void* joint);                 // 0xAD9260
};
struct JointWorld {
    char pad0[0x28];
    JointPool* joints;                              // +0x28
};
struct JointScene {
    char pad0[0x98];
    JointWorld* world;                              // +0x98, null before the scene is attached
};
// A simulation joint owned by a wrapper; destroyed in place, its memory stays in the pool.
struct Joint {
    virtual ~Joint();
    char pad04[0xC8];
    JointScene* scene;                              // +0xCC
};

// The physics object hierarchy (0xA7E1A0 / 0xA6A1C0, units n22).
class PhysObject {
public:
    virtual ~PhysObject();                          // 0xA7E1A0
};
class PhysBodyHandle : public PhysObject {
public:
    virtual ~PhysBodyHandle();                      // 0xA6A1C0
    int pad04[4];
};


// Keyframe animations (crowd L4 family, docs/CROWD_ANIMATION_RESEARCH.md). The base owns one
// loaded data block at +0x2C that the engine allocator releases.
struct AnimName {
    char* text;
    AnimName();                                     // 0xAFF1C0
    AnimName(const AnimName& o);                    // 0xAFF860
    ~AnimName();                                    // 0xAFF7A0
};
class Animation {
public:
    Animation(int type, int owner);                 // 0xB84A60
    virtual ~Animation();                           // 0xB84C70
    virtual unsigned channel_count();               // +0x04
    virtual void v08();
    virtual void v0c();
    virtual unsigned key_count(unsigned channel);   // +0x10
    virtual int copy_from(int source, int flags);   // +0x14, 0xB354F0 (shared by seven animation vtables)
    void free_data();                               // 0xB84BE0
    // Copy steps run in order by copy_from; names are provisional (behaviour not analysed).
    int node_copy_setup(int source, int flags);     // 0xBA0690
    int copy_component(int source, int flags);      // 0xB361D0
    int copy_data(int source, int flags);           // 0xB84A90
    char pad04[0x28];
    void* data;                                     // +0x2C
};
// One animated channel of an L4 (four-component linear) animation: 0x14 bytes.
struct LinearChannel {
    AnimName target;
    int pad04[4];
};
// One channel of the second keyframe kind: 0x18 bytes.
struct KeyChannel {
    AnimName target;
    int pad04[5];
};
template<class T> struct ChannelBlock {
    unsigned count;
    T* channels;                                    // +0x04
};
class LinearAnimation : public Animation {
public:
    LinearAnimation(int type, int owner) : Animation(type, owner) {}
    virtual ~LinearAnimation();
    virtual unsigned data_size();                   // vtable +0x98
    ChannelBlock<LinearChannel>* block() { return (ChannelBlock<LinearChannel>*)data; }
    void* binding;                                  // +0x30, set when bound to a target
    int binding_count;                              // +0x34
};
class KeyAnimation : public Animation {
public:
    KeyAnimation(int type, int owner) : Animation(type, owner) {}
    virtual ~KeyAnimation();
    virtual unsigned data_size();
    ChannelBlock<KeyChannel>* block() { return (ChannelBlock<KeyChannel>*)data; }
    void* binding;                                  // +0x30, set when bound to a target
    int binding_count;                              // +0x34
};

// The engine heap interface and a by-value handle to it (as in n36).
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
    void* allocate(size_t size, int align) const { return heap->alloc(size, align); }
    void* shrink(void* p, size_t size) const { return heap->resize(p, size); }
    void release(void* p) const { heap->free(p); }
};
int neon_error(int code, const char* format, ...);  // 0xA67190

// A growable array over a heap handle: capacity in elements, a growth limit and the alignment
// the storage is allocated with. Every operation returns 0 or an engine error code.
template<class T> struct NeonVector {
    HeapAlloc alloc;
    T* first;                                       // +0x04
    T* last;                                        // +0x08
    unsigned capacity;                              // +0x0C, in elements
    unsigned limit;                                 // +0x10, largest capacity allowed
    unsigned align;                                 // +0x14
    explicit NeonVector(const HeapAlloc& a)
        : alloc(a), first(0), last(0), capacity(0), limit(~0u), align(4) {}
    NeonVector(const NeonVector& o);
    ~NeonVector() { set_capacity(0, ~0u); }
    unsigned size() const { return last - first; }
    int set_capacity(unsigned count, unsigned new_limit);
    int grow(unsigned extra);
    int resize(unsigned count, const T& fill);
    int erase(T* from, T* to);
    void destroy(T* from, T* to);
};

// One key of a named track: two words.
struct TrackKey {
    int time;
    int value;
};
// A named track: its keys, the target name and one word of flags (0x20 bytes).
struct NamedTrack {
    NeonVector<TrackKey> keys;
    AnimName name;                                  // +0x18
    int flags;                                      // +0x1C
    explicit NamedTrack(const HeapAlloc& a);       // 0xB35AA0
};

// A physics component that owns a list of named tracks (vtable 0xD3E620).
class PhysComponent {
public:
    virtual ~PhysComponent();                       // 0xB36190
    HeapAlloc alloc;                                // +0x04
};
class TrackSet : public PhysComponent {
public:
    NeonVector<NamedTrack> tracks;                  // +0x08
    virtual ~TrackSet();
    int set_count(unsigned count);
};
