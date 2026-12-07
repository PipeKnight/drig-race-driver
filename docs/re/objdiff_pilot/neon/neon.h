// Shared declarations of the Neon engine matching-trial candidates (docs/re/OBJDIFF_PILOT.md,
// "Matching rate"): layouts and signatures written from the original's behaviour as the trial
// functions need them. Padding stands for fields no trial function touches yet; comments give the
// original addresses.
#pragma once
#include <stddef.h>
#include <string.h>

// 0xA6A310: a byte of a shared descriptor, 0xFF meaning "unset" (32).
struct ByteSlotDesc { char pad[0x1A]; signed char slot; };
struct ByteSlotOwner {
    int pad0, pad4;
    ByteSlotDesc* desc;              // +0x08
    int slot() const;
};

// Engine-wide helpers.
int neon_error(int code, const char* format, ...);       // 0xA67190: records an error, returns code
unsigned __stdcall neon_strlen(const char* text);        // 0xA66860: length, 0 for a null pointer

// 0xA69100: the XML document writer.
struct XmlStream {
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual void v10(); virtual void v14(); virtual void v18();
    virtual int write(const char* data, unsigned length);       // +0x1C, nonzero on failure
};
struct XmlWriter {
    XmlStream* stream;               // +0x00
    int pad4;
    int started;                     // +0x08
    bool open_tag;                   // +0x0C
    int pad10;
    int base_depth;                  // +0x14
    int pending;                     // +0x18
    int depth;                       // +0x1C
    void new_line(int indent);                                  // 0xA686B0
    int custom_text(const char* text, bool on_new_line);        // 0xA69100
};

// Vector helpers. VC8 has no cast intrinsics, so the lane rotations reinterpret by reference.
#include <emmintrin.h>
inline __m128 rotate_lanes(__m128 v) // lanes (1, 2, 3, 0)
{
    __m128i x = (const __m128i&)v;
    __m128i r = _mm_or_si128(_mm_slli_si128(x, 12), _mm_srli_si128(x, 4));
    return (__m128&)r;
}
inline __m128 rotate_halves(__m128 v) // lanes (2, 3, 0, 1)
{
    __m128i x = (const __m128i&)v;
    __m128i r = _mm_or_si128(_mm_slli_si128(x, 8), _mm_srli_si128(x, 8));
    return (__m128&)r;
}
__forceinline __m128 dot4(__m128 a, __m128 b) // the four-lane dot product in every lane
{
    __m128 t = _mm_mul_ps(a, b);
    t = _mm_add_ps(_mm_mul_ps(rotate_lanes(a), rotate_lanes(b)), t);
    return _mm_shuffle_ps(_mm_add_ps(rotate_halves(t), t), _mm_add_ps(rotate_halves(t), t), 0);
}

// The same helpers with the OR done in the float domain (orps). The original uses orps
// throughout and never merges the two rotate-halves sums; this form reproduces that in
// n15, while n03 and n14 happen to score higher with the integer OR above.
__forceinline __m128 rotate_lanes_ps(__m128 v)
{
    __m128i x = (const __m128i&)v;
    __m128i hi = _mm_slli_si128(x, 12), lo = _mm_srli_si128(x, 4);
    return _mm_or_ps((__m128&)hi, (__m128&)lo);
}
__forceinline __m128 rotate_halves_ps(__m128 v)
{
    __m128i x = (const __m128i&)v;
    __m128i hi = _mm_slli_si128(x, 8), lo = _mm_srli_si128(x, 8);
    return _mm_or_ps((__m128&)hi, (__m128&)lo);
}
__forceinline __m128 dot4_ps(__m128 a, __m128 b)
{
    __m128 t = _mm_mul_ps(a, b);
    t = _mm_add_ps(_mm_mul_ps(rotate_lanes_ps(a), rotate_lanes_ps(b)), t);
    return _mm_shuffle_ps(_mm_add_ps(rotate_halves_ps(t), t), _mm_add_ps(rotate_halves_ps(t), t), 0);
}

// Physics world (0xB15B70 schedules continuous sweeps).
struct PhysBody;
struct PhysShape;
struct ContactPair {
    char pad0[0x26];
    signed char queued;              // +0x26: negative once queued for a sweep
    char pad27;
    PhysShape* shape_b;              // +0x28 the other shape of a pair listed at +0xD4
    PhysShape* shape_a;              // +0x2C the other shape of a pair listed at +0xD0
    ContactPair* next_a;             // +0x30
    int pad34;
    ContactPair* next_b;             // +0x38
    int pad3c;
    ContactPair* next_queued;        // +0x40 world queue
    ContactPair* next_solver;        // +0x44 solver queue
};
struct PhysShape {
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual void v10(); virtual void v14();
    virtual float radius();          // +0x18
    char pad04[0xCC];
    ContactPair* pairs_a;            // +0xD0
    ContactPair* pairs_b;            // +0xD4
    PhysBody* body;                  // +0xD8 null for fixed geometry
    int padDC;
    PhysShape* next;                 // +0xE0
    char padE4[0x134];
    char disabled;                   // +0x218
};
struct PhysBody {
    char pad0[0x2A0];
    __m128 position;                 // +0x2A0 predicted centre
    char pad2B0[0x50];
    PhysBody* next;                  // +0x300
    char pad304[0x24];
    PhysShape* shapes;               // +0x328
    int pad32C, pad330;
    __m128* previous;                // +0x334 centre at the start of the step
    char pad338[0xDE];
    char sweep_fixed;                // +0x416 also sweep against fixed geometry
};
struct SweepSolver {
    int pad0, pad4;
    ContactPair* queue;              // +0x08
    void reset();                    // 0xB38EF0
    void continuous(struct PhysWorld* world); // 0xB3A700
};
struct PhysWorld {
    char pad0[0x928];
    SweepSolver** solvers;           // +0x928
    unsigned solver_count;           // +0x92C
    ContactPair* queued;             // +0x930
    bool parallel;                   // +0x934
    char pad935[0x147];
    int queued_count;                // +0xA7C
    void sweep_parallel(int wait);   // 0xB15400
    void schedule_sweeps(PhysBody* moved);   // 0xB15B70
};
extern const float sweep_radius_factor;    // 0xCAFE64 (0.75)

int __stdcall neon_fail(int code);                       // 0xA67290: reports code, returns it

// A COM-style interface (this pushed on the stack) and a holder with an "active" flag (0xB5A8E0).
struct ComObject {
    virtual void __stdcall m00(); virtual void __stdcall m04(); virtual void __stdcall m08();
    virtual void __stdcall m0c(); virtual void __stdcall m10(); virtual void __stdcall m14();
    virtual void __stdcall m18(); virtual void __stdcall m1c();
    virtual int __stdcall stop();    // +0x20: 0 or 1 on success
};
struct ComHolder {
    ComObject* object;
    bool active;                     // +0x04
    int stop();                      // 0xB5A8E0
};

// A callback object passed by pointer (0xB27850); the base destructor is out of line.
struct Callback {
    virtual void invoke();
    ~Callback();                     // 0xBAE590: restores the base vtable 0xCB954C
};
struct IntCallback : Callback {      // vtable 0xD3D754
    int value;
    IntCallback(int v) : value(v) {}
    virtual void invoke();
};
struct Dispatcher {
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual int dispatch(int a, int b, Callback* callback); // +0x10
    int dispatch_value(int a, int b, int value);            // 0xB27850
};

// The engine allocator interface and the STL allocator over it (0xA6C120 and its trees).
struct IAllocator {
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual void free(void* p);      // +0x10
};
template<class T> struct NeonAllocator {
    typedef T value_type;
    typedef T* pointer;
    typedef T& reference;
    typedef const T* const_pointer;
    typedef const T& const_reference;
    typedef size_t size_type;
    typedef ptrdiff_t difference_type;
    template<class U> struct rebind { typedef NeonAllocator<U> other; };
    IAllocator* impl;
    NeonAllocator() : impl(0) {}
    template<class U> NeonAllocator(const NeonAllocator<U>& o) : impl(o.impl) {}
    pointer address(reference x) const { return &x; }
    const_pointer address(const_reference x) const { return &x; }
    pointer allocate(size_type n);
    pointer allocate(size_type n, const void*) { return allocate(n); }
    void deallocate(pointer p, size_type) { if (impl) impl->free(p); }
    void construct(pointer p, const T& v) { new ((void*)p) T(v); }
    void destroy(pointer p) { p->~T(); }
    size_type max_size() const { return 0x7FFFFFFF / sizeof(T); }
};
template<class T, class U> bool operator==(const NeonAllocator<T>&, const NeonAllocator<U>&) { return true; }
template<class T, class U> bool operator!=(const NeonAllocator<T>&, const NeonAllocator<U>&) { return false; }

// A string with an inline buffer, owned through an engine allocator.
struct SmallString {
    int pad0;
    char* data;                      // +0x04 heap buffer or `local`
    IAllocator* alloc;               // +0x08
    char local[16];                  // +0x0C
    ~SmallString() { if (data && data != local) alloc->free(data); }
};
struct NeonObject {
    virtual ~NeonObject();
};

// A linear arena over one block (0xAB57E0).
struct LinearArena {
    virtual void v00();
    char pad04[0x24];
    unsigned base;                   // +0x28
    unsigned size;                   // +0x2C
    unsigned cursor;                 // +0x30
    virtual unsigned free_space(unsigned align); // 0xAB57E0
};

// A pool of fixed-size blocks (allocate 0xBB07B0).
struct FixedPool {
    void* allocate();
};
extern FixedPool* node_pool; // 0xF60C6C

// Pool-allocated node with two words of state (constructor 0xBAE700).
struct PoolNode {
    virtual void v00();
    int state[3];
    PoolNode(int a, int b);
    static void* operator new(size_t) { return node_pool->allocate(); }
    static void operator delete(void* p); // 0x4B7CE0
};

// Arbitrary-precision integer in 16-bit words, least significant first.
struct BigInt {
    int pad0;
    unsigned short* words;           // +0x04
    int pad8;
    unsigned capacity;               // +0x0C, words allocated
    int bits;                        // +0x10, signed bit length
    bool equals(const BigInt& other) const;              // 0xA933D0
    void trim();                                         // 0xA926E0
    void clear()
    {
        if (!words) {
            neon_error(12, "Buffer is null");
            return;
        }
        memset(words, 0, capacity * 2);
        trim();
    }
    static int __stdcall leading_zeros(unsigned short w); // 0xA929B0
    int divide(const BigInt& num, const BigInt& den, BigInt& quot, BigInt& rem); // 0xA93B20
};
