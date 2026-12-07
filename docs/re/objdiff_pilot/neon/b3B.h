// Shared declarations of the b3B matching units (0xA90000-0xAA0000: big integers and the keys
// built from them, node loading and engine helpers), written from the original's behaviour as
// these functions need them. Padding stands for fields no unit touches yet.
#pragma once
#define _SECURE_SCL 0
#include <stddef.h>
#include <string.h>
#include <new>
#include <vector>
#include <map>
#include <set>
#pragma function(memcpy, memset)

int neon_error(int code, const char* format, ...);                 // 0xA67190

// The engine heap (as in b2D.h).
struct Heap {
    virtual void v0();
    virtual void v1();
    virtual void* alloc(size_t size, int align);     // slot 2
    virtual void v3();
    virtual void free(void* p);                      // slot 4
};

// Critical-section wrapper (Enter/Leave thunks 0xA66680/0xA66690, as in b2D.h).
struct CritSec {
    char cs[0x18];                   // CRITICAL_SECTION
    void enter();
    void leave();
};
// The same critical section as an owned member (units.json names its constructor and
// destructor CriticalSection, its Enter/Leave thunks CritSec).
struct CriticalSection : CritSec {
    CriticalSection();               // 0xA66660
    ~CriticalSection();              // 0xA66670
};
// Holds a critical section for the lifetime of a scope.
struct ScopedLock {
    CritSec* cs;
    explicit ScopedLock(CritSec* c) : cs(c) { cs->enter(); }
    ~ScopedLock() { cs->leave(); }
};

// A per-thread scope that counts the errors recorded while it is alive (as in b2A.h).
struct CountScope {
    int count;
    int link;
    CountScope();                    // 0xA94820
    ~CountScope();                   // 0xA948B0
};

// A byte stream as the key and number serialisers see it.
struct ByteStream {
    virtual ~ByteStream() {}
    virtual void v1();
    virtual void v2();
    virtual void v3();
    virtual void v4();
    virtual void read(void* to, unsigned size);         // slot 5
    virtual void v6();
    virtual void write(const void* from, unsigned size); // slot 7
};

template<unsigned Bits> struct FixedBigInt;

// Arbitrary-precision integer in 16-bit words, least significant first, over storage the
// owner provides.
struct BigInt {
    unsigned short* words;           // +0x04
    int bit_capacity;                // +0x08
    unsigned capacity;               // +0x0C, words available
    int bits;                        // +0x10, signed bit length

    BigInt(void* storage, unsigned bit_count);       // 0xA92DB0
    BigInt(void* storage, unsigned bit_count, bool positive, const void* data, unsigned size);
    BigInt(void* storage, unsigned bit_count, int value);  // 0xA935C0
    virtual ~BigInt();               // 0xA92610

    void trim();                                         // 0xA926E0
    unsigned serialized_size() const;                    // 0xA928D0
    static int __stdcall leading_zeros(unsigned short w); // 0xA929B0
    bool equals(const BigInt& other) const;              // 0xA933D0
    bool less(const BigInt& other) const;                // 0xA92A10
    bool greater(const BigInt& other) const;             // 0xA92B00
    BigInt& assign(const BigInt& other);                 // 0xA93380

    int write(ByteStream* stream) const;                 // 0xA92620
    int read(ByteStream* stream, bool swap);             // 0xA92F30
    int exclusive_or(const BigInt& other, BigInt& out) const;   // 0xA92BF0
    int shift_left(unsigned count, BigInt& out) const;          // 0xA92C40
    int shift_right(unsigned count, BigInt& out) const;         // 0xA92CF0
    int set(int value);                                         // 0xA93010
    void add(const BigInt& a, const BigInt& b, BigInt& out);    // 0xA93240
    void subtract(const BigInt& a, const BigInt& b, BigInt& out); // 0xA932E0
    int multiply_words(const BigInt& a, const BigInt& b, BigInt& out); // 0xA93610
    int multiply(const BigInt& other, BigInt& out);             // 0xA93F50
    void signed_add(const BigInt& a, const BigInt& b, BigInt& out); // 0xA93470

    BigInt& operator^=(const BigInt& other);             // 0xA924B0
    BigInt& operator<<=(unsigned count);                 // 0xA92550
    BigInt& operator>>=(unsigned count);                 // 0xA96400
    bool operator==(int value) const;                    // 0xA964A0
    bool operator>(int value) const;                     // 0xA96540
    FixedBigInt<0x800> copy_value(const BigInt& value);  // 0xA965E0
    FixedBigInt<0x800> operator*(const BigInt& other);   // 0xA96940

    void clear()
    {
        if (!words) {
            neon_error(12, "Buffer is null");
            return;
        }
        memset(words, 0, capacity * 2);
        trim();
    }
};

// A big integer with its own storage for Bits bits.
template<unsigned Bits> struct FixedBigInt : BigInt {
    unsigned short storage[Bits / 16];
    FixedBigInt() : BigInt(storage, Bits) {}
    FixedBigInt(int value) : BigInt(storage, Bits, value) {}
    ~FixedBigInt() {}
};

// A buffer drawn from a heap and guarded by a lock.
struct LockedBuffer {
    int pad0;
    Heap* heap;                      // +0x04
    int pad8;
    void* data;                      // +0x0C
    char pad10[0x18];
    CritSec lock;                    // +0x28
    void release();                  // 0xA91150
};

// Node loading through a node factory (as in n23).
class LoadedNode {
public:
    virtual void reserved0();
    virtual void reserved1();
    virtual ~LoadedNode();
    int fields[7];
    int ready;                       // +0x20
};
class NodeFactory {
public:
    LoadedNode* create(const int* type, int key, int* status);   // 0xBA5070
    int finish(LoadedNode* node);                                // 0xBA5AF0
    LoadedNode* load(int key, int* status_out);                  // 0xA91D10
};
extern const int g_loaded_node_type;                             // 0xF5E0F0

// A byte stream over a caller's memory block (constructor 0xA97060, vtable 0xD34120).
struct MemoryStream : ByteStream {
    const void* data;                // +0x04
    unsigned size;                   // +0x08
    unsigned position;               // +0x0C
    int error;                       // +0x10
    MemoryStream(const void* data, unsigned size);
};

// RSA-style key files: a four-character tag and two 2048-bit numbers.
enum {
    PUBLIC_KEY_TAG = 0x4B425550,     // "PUBK"
    PRIVATE_KEY_TAG = 0x4B565250,    // "PRVK"
};
struct PublicKey {
    unsigned tag;                    // +0x000
    FixedBigInt<0x800> modulus;      // +0x004
    FixedBigInt<0x800> exponent;     // +0x118
    PublicKey();                           // 0xA966B0
    int write(ByteStream* stream) const;   // 0xA94970
};
struct PrivateKey {
    unsigned tag;                    // +0x000
    FixedBigInt<0x800> modulus;      // +0x004
    FixedBigInt<0x800> exponent;     // +0x118
    int write(ByteStream* stream) const;   // 0xA94A10
    int read(ByteStream* stream);          // 0xA94E00
    int load(const void* data);            // 0xA94E90
};

inline unsigned swap32(unsigned x)
{
    return x >> 24 | (x >> 8 & 0xFF00) | (x << 8 & 0xFF0000) | x << 24;
}

// An STL allocator over an engine heap (as in b1B.h).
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

// A Win32 event owned by an object (as in b1B.h); slot 1 waits on it.
struct WaitEvent {
    void* handle;                    // +0x04
    int pad8;
    virtual ~WaitEvent();            // 0xA6FE20
    virtual int wait(int timeout);
};
struct TaskBase {                    // vtable 0xCEF2A8
    virtual ~TaskBase() {}
    void stop();                     // 0xA6FF20: clears the running flag at +4
};

void __stdcall str_copy(char* to, const char* from, int size); // 0xA66940

// A string over a fixed buffer of known capacity; assignment copies the text into it.
struct FixedString {
    int capacity;                    // +0x00
    char* text;                      // +0x04
    FixedString& operator=(const FixedString& other)
    {
        str_copy(text, other.text, capacity);
        return *this;
    }
};
// One content record of the content manager (0x110 bytes; its assignment, 0xA97D90, is the
// implicit one).
struct ContentEntry {
    FixedString name;                // +0x000
    char path[0x104];                // +0x008
    int value;                       // +0x10C
};

// The engine's content manager ("NeContentManager", vtable 0xD34338): a task with a list of
// content records, guarded by a lock and finished through an event.
struct ContentManager : TaskBase {
    int pad4[4];
    std::vector<ContentEntry, HeapAllocator<ContentEntry> > entries; // +0x14
    int pad24;
    CriticalSection lock;            // +0x28
    int pad40[4];
    WaitEvent event;                 // +0x50
    char pad5c[0x10C];
    int status;                      // +0x168

    virtual ~ContentManager();                       // 0xA97910
    int wait(int* status_out, int timeout);          // 0xA971F0
    void post(int command);                          // 0xA97100
    int get_entry(unsigned index, ContentEntry* out); // 0xA97490
};

// A byte range of one content source: source id, 64-bit start and 32-bit length.
struct ContentRegion {
    int pad0;
    int source;                      // +0x04
    unsigned __int64 offset;         // +0x08
    unsigned size;                   // +0x10
};
// 0xA987E0: clips the range [start, stop) of a source against a region; bit 0 of the result
// says start lies in the region, bit 1 that stop does.
int __stdcall clip_to_region(int source, unsigned __int64 start, unsigned __int64 stop,
                             const ContentRegion* region, unsigned* skip, unsigned* length,
                             unsigned* rest);

// Kernel32 imports (no Windows SDK in the toolchain).
extern "C" __declspec(dllimport) long __stdcall InterlockedIncrement(long volatile* value);
extern "C" __declspec(dllimport) long __stdcall InterlockedDecrement(long volatile* value);

// Reference-counted objects of one family whose counted pointers change under their own global
// lock (the same scheme as SharedRef in b3A.h, with another lock): the count sits after the
// vptr and slot 1 destroys the object when the last reference goes.
struct CountedObject {
    virtual void v0();
    virtual void destroy();          // slot 1
    long refs;                       // +0x04
};
extern CritSec g_counted_lock;       // 0xEC1D2C
struct CountedRef {
    CountedObject* p;
    ~CountedRef();                                  // 0xA9BBB0
    CountedRef& operator=(const CountedRef& other); // 0xA9BC30
    CountedRef& operator=(CountedObject* q);        // 0xA9BCD0
};

// Counted objects by id (its insert is 0xA9BF60; the node insert it calls folds with the name
// map's one).
typedef std::map<unsigned, CountedObject*, std::less<unsigned>,
                 HeapAllocator<std::pair<const unsigned, CountedObject*> > > CountedObjectMap;

// Address space handed out in pages of page_size from base; use counts are kept per group of
// pages_per_group pages.
struct PageSpace {
    int pad0[2];
    unsigned page_size;              // +0x08, a power of two
    unsigned base;                   // +0x0C
    char pad10[0x608];
    unsigned group_use[0x3000];      // +0x618
    unsigned pages_per_group;        // +0xC618
    unsigned count_used_groups(unsigned offset, unsigned size) const; // 0xA9C540
};
inline unsigned align_up(unsigned value, unsigned align)
{
    return (value + align - 1) & ~(align - 1);
}

// The platform device base (constructor 0xAA5910, vtable 0xD35458) and the display device
// built on it (vtable 0xD34B78; it reports "Unable to enumerate display settings").
struct DeviceBase {
    DeviceBase(void* owner);         // 0xAA5910
    virtual void v0();
    char pad4[0x1D0];
};
struct DisplayDevice : DeviceBase {
    void* mode_list;                 // +0x1D4
    unsigned mode_count;             // +0x1D8
    unsigned mode_capacity;          // +0x1DC
    unsigned char desktop_mode[0x38]; // +0x1E0
    bool fullscreen;                 // +0x218
    int width;                       // +0x21C
    int height;                      // +0x220
    bool active;                     // +0x224
    bool minimised;                  // +0x225
    int window;                      // +0x228
    int x;                           // +0x22C
    int y;                           // +0x230
    DisplayDevice(void* owner);      // 0xA9C690
    virtual void v0();
};

// A fixed 260-character name (as in b2D.h, there over TextBuf).
struct NameString {
    int capacity;                    // +0x00
    char* text;                      // +0x04
    char storage[0x104];             // +0x08
    NameString(const NameString& other)
    {
        const char* from = other.text;
        capacity = sizeof storage;
        text = storage;
        str_copy(text, from, capacity);
    }
    void assign(const NameString& other);   // 0x5E17E0
};
// A queued stream request (base destructor 0xBA6D20, vtable 0xCE7724) and the one that names
// a path (0x134 bytes, vtable 0xD04BDC).
struct StreamRequest {
    virtual ~StreamRequest();
};
struct PathRequest : StreamRequest {
    int field4, field8, fieldC, field10, field14, field18; // +0x04
    bool flag;                       // +0x1C
    int field20, field24;            // +0x20
    NameString path;                 // +0x28
    PathRequest(const PathRequest& other); // 0xA9E060
    virtual ~PathRequest();
};

// A Win32 event as a member (vtable 0xD316AC in b1C.h): slot 1 waits, slot 5 signals.
struct SignalEvent {
    virtual void v00();
    virtual void wait(int timeout);  // +0x04
    virtual void v08();
    virtual void v0C();
    virtual void v10();
    virtual void set();              // +0x14
    void* handle;
};
// A counting semaphore member: slot 5 releases a number of waiters.
struct Semaphore {
    virtual void v00();
    virtual void v04();
    virtual void v08();
    virtual void v0C();
    virtual void v10();
    virtual void release(int count); // +0x14
    void* handle;
};

// A counted object shared under g_shared_lock (as in b3A.h).
struct SharedObject {
    virtual void v0();
    virtual void destroy();          // slot 1
    long refs;                       // +0x04
};
extern CritSec g_shared_lock;        // 0xE58C3C
struct SharedRef {
    SharedObject* p;
    SharedRef(SharedObject* q = 0)
    {
        g_shared_lock.enter();
        p = q;
        if (p)
            InterlockedIncrement(&p->refs);
        g_shared_lock.leave();
    }
    SharedRef(const SharedRef& other)
    {
        g_shared_lock.enter();
        SharedObject* q = other.p;
        if (q)
            InterlockedIncrement(&q->refs);
        g_shared_lock.leave();
        p = q;
    }
    ~SharedRef();                    // 0x67CF70: drops the reference
};
inline bool operator==(const SharedRef& a, const SharedRef& b) { return a.p == b.p; }
inline bool operator!=(const SharedRef& a, const SharedRef& b) { return a.p != b.p; }
inline bool operator<(const SharedRef& a, const SharedRef& b) { return a.p < b.p; }
typedef std::set<SharedRef, std::less<SharedRef>, HeapAllocator<SharedRef> > SharedSet;

// One queued stream operation (a SharedObject): its status, the path and the device handle.
struct StreamOp : SharedObject {
    int pad8[3];
    int status;                      // +0x14
    NameString path;                 // +0x18
    int pad124[5];
    int kind;                        // +0x138
    int pad13c[13];
    int handle;                      // +0x170: -1 while closed
    int pad174[3];
    int mode;                        // +0x180
};
// The device a stream worker drives (held at worker +0x20).
struct StreamDevice {
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0C();
    virtual void v10(); virtual void v14(); virtual void v18(); virtual void v1C();
    virtual void v20(); virtual void v24(); virtual void v28(); virtual void v2C();
    virtual int start(int handle, int position, int length, int mode);   // +0x30
    virtual int finish(int handle, int mode);                           // +0x34
    virtual int open(const char* path, int mode);                       // +0x38
    virtual void v3C(); virtual void v40(); virtual void v44(); virtual void v48();
    virtual void v4C(); virtual void v50(); virtual void v54();
    virtual void wake();                                                // +0x58
    int get_path(SharedRef op, NameString* path);                       // 0xA9EAA0
};
// The worker thread of a stream device (vtable 0xD35190).
struct StreamWorker : TaskBase {
    bool running;                    // +0x04
    SignalEvent started;             // +0x08
    SignalEvent finished;            // +0x10
    int pad18[2];
    StreamDevice* device;            // +0x20
    Heap* heap;                      // +0x24
    int pad28[43];
    CritSec lock;                    // +0xD4
    int padEC[33];
    SharedSet pending;               // +0x170
    Semaphore requests;              // +0x188
    bool stopping;                   // +0x190
    SignalEvent wake;                // +0x194
    int pad19c[4];
    SharedRef current;               // +0x1AC
    int pad1b0;
    int position;                    // +0x1B4
    int pad1b8[2];
    int length;                      // +0x1C0
    void shutdown();                 // 0xA9E9C0
    int start_current();             // 0xA9F230
    int open_current();              // 0xA9F2D0
    bool finish_current();           // 0xA9FF10
};
