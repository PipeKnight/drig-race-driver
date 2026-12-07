// Shared declarations of the b2E matching units (0xB30000-0xB34000): a third keyframe track kind
// (time plus four floats per key) with its track array, and three more keyframe animation kinds.
// Builds on b2C.h (heap handle, NeonVector, AnimName, streams, the animation base).
#pragma once
#ifdef B2E_TIMESET
// Units that gather key times into a set build on b2A.h (STL, heap allocator) instead of b2C.h.
#define B2A_STL
#include "b2A.h"
#include <set>

// The distinct key times of an animation, sorted (tree insert 0xB32100, node 0xB31920).
typedef std::set<float, std::less<float>, HeapAllocator<float> > TimeSet;
extern Heap* g_anim_heap;                           // 0xEC0A6C: heap of the conversion sets

// A keyframe animation seen as channels of timed keys (vtables 0xD3E3B4-ish and 0xD3E4E4-ish
// hold the block-size method 0xB32800).
class KeySource {
public:
    virtual void v00();
    virtual unsigned channel_count();               // +0x04
    virtual void v08();
    virtual void v0c();
    virtual unsigned key_count(unsigned channel);   // +0x10
    virtual void v14();
    virtual float key_time(unsigned channel, unsigned key);    // +0x18
    void collect_key_times(TimeSet& times);         // 0xB34060
    unsigned pose_block_size();                     // 0xB32800
};
#else
#include "b2C.h"

// Key of the third kind: a time and four floats (0x14 bytes).
struct QuatKey {
    float time;
    float value[4];
};

// A named track of the third kind: keys, target name and one word of flags (0x20 bytes).
struct QuatTrack {
    NeonVector<QuatKey> keys;
    AnimName name;                                  // +0x18
    int flags;                                      // +0x1C
    explicit QuatTrack(const HeapAlloc& a);
};

// Component that owns a list of third-kind tracks.
class QuatTrackSet : public PhysComponent {
public:
    NeonVector<QuatTrack> tracks;                   // +0x08
    virtual ~QuatTrackSet();
    int set_count(unsigned count);
};

// A channel of eight bytes: target name and a semantic id.
struct NameChannel {
    AnimName target;
    int semantic;                                   // +0x04
};
// Four floats written as one element (basic type 3).
struct Float4 {
    float v[4];
};
// The data block of the eight-byte-channel kinds: channel and key counts, then the channel table,
// one time per key and one four-float value per channel and key.
struct NameChannelBlock {
    unsigned count;
    unsigned key_count;                             // +0x04
    int pad08[2];
    NameChannel* channels;                          // +0x10
    float* times;                                   // +0x14
    Float4* values;                                 // +0x18
};
extern char g_pose_block_end;                       // 0xF59D38
extern char g_pose2_block_end;                      // 0xF59E38
extern char g_quat_block_end;                       // 0xF59DB8

// A channel of the 0x14-byte kind: name, semantic id and key arrays (a time and four floats per key).
struct QuatChannel {
    AnimName target;
    int semantic;                                   // +0x04
    unsigned key_count;                             // +0x08
    float* times;                                   // +0x0C
    Float4* values;                                 // +0x10
};

// Keyframe animation kind with eight-byte channels (vtable 0xD3E2C8).
class PoseAnimation : public Animation {
public:
    PoseAnimation(int type, int owner) : Animation(type, owner) {}
    virtual ~PoseAnimation();
    NameChannelBlock* block() { return (NameChannelBlock*)data; }
    void write(DataStream* s);                      // 0xB305C0
    void* binding;                                  // +0x30
    int binding_count;                              // +0x34
};
// Keyframe animation kind with 0x14-byte channels (vtable 0xD3E3F0).
class QuatAnimation : public Animation {
public:
    QuatAnimation(int type, int owner) : Animation(type, owner) {}
    virtual ~QuatAnimation();
    ChannelBlock<QuatChannel>* block() { return (ChannelBlock<QuatChannel>*)data; }
    void write(DataStream* s);                      // 0xB32990
    void* binding;                                  // +0x30
    int binding_count;                              // +0x34
};
// Second keyframe animation kind with eight-byte channels (vtable 0xD3E458).
class PoseAnimation2 : public Animation {
public:
    PoseAnimation2(int type, int owner) : Animation(type, owner) {}
    virtual ~PoseAnimation2();
    NameChannelBlock* block() { return (NameChannelBlock*)data; }
    void write(DataStream* s);                      // 0xB33680
    void* binding;                                  // +0x30
    int binding_count;                              // +0x34
};
#endif
