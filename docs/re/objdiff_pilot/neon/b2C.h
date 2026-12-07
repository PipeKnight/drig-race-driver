// Shared declarations of the b2C matching units (0xB2D000-0xB30000): two more keyframe
// animation kinds with their track arrays, written from the original's behaviour as these
// functions need them. The array template and the animation base repeat b2F.h.
#pragma once
#include <stddef.h>
#include <new>

// A heap-held animation target name (0xAFF1C0 family).
struct AnimName {
    char* text;
    AnimName();                                     // 0xAFF1C0
    AnimName(const AnimName& o);                    // 0xAFF860
    ~AnimName();                                    // 0xAFF7A0
    AnimName& operator=(const char* s);             // 0xAFF840
    const char* c_str() const;                      // 0xAFF440
};

// Looks up the semantic id of a transform channel by its name (0xB707D0).
int transform_semantic(const char* name);

// Element descriptors the serialisation streams convert by (0xE54400 a 32-bit word, 0xE54580
// a byte of text).
struct TypeDesc {
    void* info;
};
extern TypeDesc g_type_word;                        // 0xE54400
extern TypeDesc g_type_char;                        // 0xE54580

// A typed serialisation stream: reads and writes counted arrays of described elements.
class DataStream {
public:
    virtual void v00();
    virtual void v04();
    virtual void v08();
    virtual void v0c();
    virtual void v10();
    virtual void v14();
    virtual void read(const TypeDesc* type, void* to, unsigned count);          // +0x18
    virtual void v1c();
    virtual void v20();
    virtual void v24();
    virtual void v28();
    virtual int begin_block(const void* tag);                                   // +0x2C
    virtual void v30();
    virtual void end_block(const void* tag);                                    // +0x34
    virtual void write(const TypeDesc* type, const void* from, unsigned count); // +0x38
};

// A list of named entries behind virtual accessors (0xB2FA40 appends one).
class NamedList {
public:
    virtual void v00();
    virtual int count();                            // +0x04
    virtual void v08();
    virtual void v0c();
    virtual void v10();
    virtual void v14();
    virtual void v18();
    virtual void v1c();
    virtual void set_count(int n);                  // +0x20
    virtual void set_name(int i, AnimName name);    // +0x24
    virtual void set_value(int i, int value);       // +0x28
    int push_back(AnimName name, int value);
};

// Returns the element descriptor of a basic type (0x4B21D0; 0 float, 4 32-bit word).
const TypeDesc* basic_type(int kind);
extern char g_block_end;                            // 0xF59C38
extern char g_vec_block_end;                        // 0xF59CB8
unsigned __stdcall neon_strlen(const char* s);      // 0xA66860
// Returns the name of a transform channel semantic id (0xB707A0).
const char* transform_semantic_name(int id);

class Animation {
public:
    Animation(int type, int owner);                 // 0xB84A60
    virtual ~Animation();                           // 0xB84C70
    virtual unsigned channel_count();               // +0x04
    virtual void v08();
    virtual void v0c();
    virtual unsigned key_count(unsigned channel);   // +0x10
    virtual int copy_from(int source, int flags);   // +0x14
    void free_data();                               // 0xB84BE0
    int write(DataStream* s);                       // 0xB84B80
    char pad04[0x28];
    void* data;                                     // +0x2C
};

// One animated channel (0x14 bytes): its target name, transform semantic id and key arrays
// (a time and a 20-float block per key).
struct AnimChannel {
    AnimName target;
    int semantic;                                   // +0x04
    unsigned key_count;                             // +0x08
    float* times;                                   // +0x0C
    float (*values)[20];                            // +0x10
};
// A channel of the six-word kind (0x18 bytes): name, semantic id, an unwritten word and key
// arrays (a time and five floats per key).
struct VecChannel {
    AnimName target;
    int semantic;                                   // +0x04
    int pad08;
    unsigned key_count;                             // +0x0C
    float* times;                                   // +0x10
    float (*values)[5];                             // +0x14
};
template<class T> struct ChannelBlock {
    unsigned count;
    T* channels;                                    // +0x04
};

// The first kind (vtable 0xD3E028): every key is a time plus a 20-float transform block.
class XformAnimation : public Animation {
public:
    XformAnimation(int type, int owner) : Animation(type, owner) {}
    virtual ~XformAnimation();
    virtual unsigned data_size();
    ChannelBlock<AnimChannel>* block() { return (ChannelBlock<AnimChannel>*)data; }
    void write(DataStream* s);                      // 0xB2D0A0
    void* binding;                                  // +0x30
    int binding_count;                              // +0x34
};
// The second kind (vtable 0xD3E1A8): keys of six words.
class VecAnimation : public Animation {
public:
    VecAnimation(int type, int owner) : Animation(type, owner) {}
    virtual ~VecAnimation();
    virtual unsigned data_size();
    ChannelBlock<VecChannel>* block() { return (ChannelBlock<VecChannel>*)data; }
    void write(DataStream* s);                      // 0xB2EC30
    void* binding;                                  // +0x30
    int binding_count;                              // +0x34
};

// The engine heap interface and a by-value handle to it.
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

// A growable array over a heap handle (see b2F.h): capacity in elements, a growth limit and
// the storage alignment. Every operation returns 0 or an engine error code.
template<class T> struct NeonVector {
    HeapAlloc alloc;
    T* first;                                       // +0x04
    T* last;                                        // +0x08
    unsigned capacity;                              // +0x0C, in elements
    unsigned limit;                                 // +0x10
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

// Key of the first kind: a time and a 20-float block (0x54 bytes).
struct XformKey {
    float time;
    float value[20];
};
// Key of the second kind: a time and five floats (0x18 bytes).
struct VecKey {
    float time;
    float value[5];
};

// A named track: its keys, the target name and one word of flags (0x20 bytes).
struct XformTrack {
    NeonVector<XformKey> keys;
    AnimName name;                                  // +0x18
    int flags;                                      // +0x1C
    explicit XformTrack(const HeapAlloc& a);
};
struct VecTrack {
    NeonVector<VecKey> keys;
    AnimName name;                                  // +0x18
    int flags;                                      // +0x1C
    explicit VecTrack(const HeapAlloc& a);
};

class PhysComponent {
public:
    virtual ~PhysComponent();                       // 0xB36190
    HeapAlloc alloc;                                // +0x04
};
// Components that own a list of tracks (vtables 0xD3E0C8 and 0xD3E1E8).
class XformTrackSet : public PhysComponent {
public:
    NeonVector<XformTrack> tracks;                  // +0x08
    virtual ~XformTrackSet();
    int set_count(unsigned count);
};
class VecTrackSet : public PhysComponent {
public:
    NeonVector<VecTrack> tracks;                    // +0x08
    virtual ~VecTrackSet();
    int set_count(unsigned count);
};
