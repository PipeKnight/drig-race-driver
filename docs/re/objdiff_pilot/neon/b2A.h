// Shared declarations of the b2A matching units (0xA68000-0xA6C000: Mersenne Twister, XML
// writer, timer and STL helpers), written from the original's behaviour as these functions need
// them. Padding stands for fields no unit touches yet.
#pragma once
#include <stddef.h>
#include <string.h>

int neon_error(int code, const char* format, ...);       // 0xA67190: records an error, returns code
unsigned __stdcall neon_strlen(const char* text);        // 0xA66860: length, 0 for a null pointer
int __stdcall neon_strcmp(const char* a, const char* b); // 0xA66720: 0 when the strings are equal

// A per-thread scope that counts the errors recorded while it is alive (as in b1B.h).
struct CountScope {
    int count;
    int link;
    CountScope();                    // 0xA94820
    ~CountScope();                   // 0xA948B0
};

// The Mersenne Twister generator (0xA68440 constructor, units u13/u15/u17).
struct Mt {
    int pad0, pad4;
    unsigned state[624];             // +0x08
    unsigned index;                  // +0x9C8, 624 means "refill before the next draw"
    explicit Mt(unsigned seed);
    void seed(unsigned value);       // 0xA68260
    unsigned next();                 // 0xA682A0
    static unsigned mag01[2];        // 0xE51CA4: 0 and the twist matrix
};

// The engine heap interface and a by-value handle to it (as in b2F.h).
class Heap {
public:
    virtual void v0();
    virtual void v1();
    virtual void* alloc(size_t size, int align);    // slot 2
    virtual void* resize(void* p, size_t size);     // slot 3
    virtual void free(void* p);                     // slot 4
    // Destroys an object allocated here and returns its memory; null does nothing.
    template<class T> void destroy(T* p)
    {
        if (p) {
            p->~T();
            free(p);
        }
    }
};
struct HeapAlloc {
    Heap* heap;
    HeapAlloc copy() const;          // 0x46A760: out-of-line handle copy
};

// The output stream the XML writer formats into.
struct XmlStream {
    virtual void v00(); virtual void v04(); virtual void v08(); virtual void v0c();
    virtual void v10(); virtual void v14(); virtual void v18();
    virtual int write(const char* data, unsigned length);       // +0x1C, nonzero on failure
    virtual int put(char c);                                    // +0x20, nonzero on failure
    virtual void v24(); virtual void v28(); virtual void v2c(); virtual void v30();
    virtual void v34(); virtual void v38(); virtual void v3c(); virtual void v40();
    virtual void v44(); virtual void v48(); virtual void v4c(); virtual void v50();
    virtual void v54(); virtual void v58();
    virtual bool writable();                                    // +0x5C
};

// One XML escape: the character, its entity text and the entity length (10 bytes).
struct XmlEscape {
    char ch;
    char text[8];
    signed char length;
};
extern const XmlEscape xml_escapes[5];                          // 0xD31160

// The XML document writer (0xA68870). The name stack holds one entry per open element and its
// attributes: a length byte (name length + 2, the distance to the next entry) and the name.
struct XmlWriter {
    XmlStream* stream;               // +0x00
    HeapAlloc alloc;                 // +0x04
    unsigned depth;                  // +0x08: 0 before documentBegin, then open elements + 1
    bool open_tag;                   // +0x0C: the current start tag still takes attributes
    unsigned stack_size;             // +0x10
    char* stack;                     // +0x14
    char* tag;                       // +0x18: the entry of the innermost element
    char* top;                       // +0x1C
    XmlWriter(XmlStream* s, const HeapAlloc& a, unsigned size);   // 0xA68870
    static bool __stdcall is_name(const char* name);            // 0xA684D0
    int write(const char* text);                                // 0xA68540
    void abort()                     // drops the document after an error
    {
        depth = 0;
        open_tag = false;
        tag = 0;
        top = stack;
    }
    int begin();                                                // 0xA68590
    int push_name(const char* name, bool element);              // 0xA68620
    void new_line(int open_bracket);                            // 0xA686B0
    int write_escaped(const char* text);                        // 0xA68760
    int element_begin(const char* name);                        // 0xA688C0
    int element_end();                                          // 0xA68990
    int attribute(const char* name, const char* value);         // 0xA68B00
    int comment(const char* text);                              // 0xA68FE0
    int custom_text(const char* text, bool on_new_line);        // 0xA69100
    int end(bool terminate);                                    // 0xA69180
};

// Counter conversions and a stopwatch over the performance counter.
union PerfCount {
    struct { unsigned low; long high; } parts;
    __int64 quad;
};
extern "C" __declspec(dllimport) int __stdcall QueryPerformanceCounter(PerfCount* count);
extern "C" __declspec(dllimport) int __stdcall QueryPerformanceFrequency(PerfCount* frequency);
extern "C" __declspec(dllimport) unsigned long __stdcall GetTickCount();
__int64 __cdecl ms_to_ticks(__int64 frequency, unsigned ms);   // 0xA6B860
struct Timer {                       // vtable 0xD314F4
    virtual ~Timer();
    __int64 start;                   // +0x08: counter at start
    __int64 stop;                    // +0x10: counter at stop, 0 while running
    __int64 frequency;               // +0x18: counts per second
    Timer();                                        // 0xA6B960
    static __int64 now();                           // 0xA6BBF0: corrected counter value
    __int64 elapsed() const { return stop != 0 ? stop - start : now() - start; }
    __int64 plus(const Timer& other) const;         // 0xA6BA30
    __int64 minus(const Timer& other) const;        // 0xA6BAA0
    __int64 times(const Timer& other) const;        // 0xA6BB20
    __int64 ratio(const Timer& other) const;        // 0xA6BB80
    static unsigned long tick_base;                 // 0xEC0998: GetTickCount at the first call
    static bool tick_base_set;                      // 0xEC099C
    static __int64 tick_offset;                     // 0xEC09A0: counter minus tick time at calibration
    static __int64 counter_frequency;               // 0xEC09A8
    static bool calibrated;                         // 0xEC09B0
    static __int64 correction;                      // 0xEC09B8: added to every counter read
};

// A physics body and the wrapper object that owns it (body layout as SimBody in b2D.h).
class PhysObject {
public:
    virtual ~PhysObject();               // 0xA7E1A0
};
struct JointPool {
    bool remove_joint(void* block);      // 0xAD9260: returns a block to the pool
};
struct BodyPoolWorld {
    char pad0[0x24];
    JointPool* pool;                     // +0x24
};
struct BodyScene {
    char pad0[0x98];
    BodyPoolWorld* world;                // +0x98
};
// Objects attached to a body unlink themselves from its lists when destroyed.
struct BodyPart {
    virtual ~BodyPart();
    char pad4[0x4C];
    PhysObject* owner;                   // +0x50: wrapper that owns the part, if any
};
struct BodyContact {
    virtual ~BodyContact();
    char pad4[0x218];
    PhysObject* owner;                   // +0x21C
};
struct SimBody {
    char pad0[0x320];
    BodyPart* parts_a;                   // +0x320
    BodyPart* parts_b;                   // +0x324
    BodyContact* contacts;               // +0x328
    BodyScene* scene;                    // +0x32C
    void detach();                       // 0xB0F8A0
};
class BodyWrapper : public PhysObject {  // vtable 0xD314E4
public:
    int pad4;
    SimBody* body;                       // +0x08
    virtual ~BodyWrapper();              // 0xA69C00
};

#ifdef B2A_STL
// Units that use the STL define B2A_STL before including this header.
#define _SECURE_SCL 0
#include <hash_map>

// An STL allocator over an engine heap; a null heap allocates nothing and frees nothing (as
// HeapAllocator in b1B.h); copies go through HeapAlloc::copy, as EngineAllocator in n232).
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
    explicit HeapAllocator(Heap* heap) { impl.heap = heap; }
    ~HeapAllocator() {}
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
// Allocators compare equal when they draw from the same heap; the test compares handle copies.
template<class T, class U> bool operator==(const HeapAllocator<T>& a, const HeapAllocator<U>& b) { return a.impl.copy().heap == b.impl.copy().heap; }
template<class T, class U> bool operator!=(const HeapAllocator<T>& a, const HeapAllocator<U>& b) { return !(a == b); }

// A message posted to the hub; the type selects the handler.
struct Message {
    virtual ~Message();
    virtual const char* type();      // the type name handlers are bound to
};
struct MessageHandler {
    virtual ~MessageHandler();
    virtual bool handle(Message* message);   // false stops the pump
};
// The thread-safe FIFO the messages wait in (pop 0xA66D50, as IntQueue in b1A.h).
struct MessageQueue {
    char pad00[0x98];
    void* head;                          // +0x98
    void* tail;                          // +0x9C
    MessageQueue(unsigned bytes, const struct ArenaHandle& arena); // 0xA66CB0
    bool pop(Message** out);
    ~MessageQueue();                     // 0xA66DB0
    static unsigned __cdecl storage_size(unsigned length); // 0xA66B80: bytes for length messages
};
// Owned members of the hub whose destructors are out of line.
struct HubBase {                         // destructor 0xA8FF20
    virtual ~HubBase();
    char pad04[0xC];
};
struct CriticalSection {                 // as in b1B.h
    char cs[0x18];
    ~CriticalSection();                  // 0xA66670
};
struct WaitEvent {                       // as in b1B.h
    void* handle;                        // +0x04
    int pad8;
    WaitEvent();                         // 0xA6FDD0
    virtual ~WaitEvent();                // 0xA6FE20
};
// The hub's base with its lock; its destructor is inline.
struct HubCore : HubBase {
    explicit HubCore(const char* name);  // 0xB09EB0
    CriticalSection lock;                // +0x10
};
// The source the hub's heaps reserve their memory blocks from; its slot 2 takes a size, an
// alignment, a size limit and a descriptor, unlike Heap::alloc.
extern unsigned heap_tag;                // 0xEC0A70
struct HeapTag {
    unsigned id;
    HeapTag() : id(heap_tag) {}
};
struct AlignedHeapTag : HeapTag {
    unsigned align;
    explicit AlignedHeapTag(unsigned a) : align(a) {}
};
struct ArenaSource {
    virtual void v0();
    virtual void v1();
    virtual void* reserve(unsigned size, int flags, unsigned limit, const HeapTag* tag); // slot 2
    virtual void v3();
    virtual void free(void* p);          // slot 4
};
struct ArenaHandle {
    ArenaSource* heap;
    // The hub hands its queue a handle over one of its own heaps: Heap and ArenaSource
    // look like one engine interface (reserve at slot 2, free at slot 4); modelled as a cast.
    explicit ArenaHandle(Heap* h) : heap((ArenaSource*)h) {}
};
struct MessageHeapBase : Heap {
    explicit MessageHeapBase(void* memory); // 0x8B3F70
    char pad04[0x74];
};
struct MessageHeap : MessageHeapBase {   // vtable 0xD30FD0
    MessageHeap(const ArenaHandle& arena, unsigned size, const HeapTag& tag = HeapTag())
        : MessageHeapBase(arena.heap->reserve(size, 1, size, &tag))
    {
        owner = arena.heap;
    }
    ArenaSource* owner;                  // +0x78
    ~MessageHeap();                      // 0xA66E70
};
struct BlockHeapBase : Heap {
    explicit BlockHeapBase(void* memory); // 0xA70370
    char pad04[0x24];
    void* block;                         // +0x28
    char pad2c[0x40];
    ArenaSource* owner;                  // +0x6C: the source the block came from
    ~BlockHeapBase();                    // 0xA6FF30
};
// A heap over one block, freeing the block when destroyed (vtable 0xCDFE80).
struct BlockHeap : BlockHeapBase {
    BlockHeap(const ArenaHandle& arena, unsigned size, const HeapTag& tag = AlignedHeapTag(0x20))
        : BlockHeapBase(arena.heap->reserve(size, 1, size, &tag))
    {
        owner = arena.heap;
    }
    ~BlockHeap()
    {
        if (block)
            owner->free(block);
    }
};
// Orders type names by their text; the map hashes them with the library's string hash.
struct TypeNameLess {
    TypeNameLess() {}
    bool operator()(const char* a, const char* b) const { return neon_strcmp(a, b) < 0; }
};
// The message hub (vtable 0xD314E8): queued messages and one handler per message type.
struct MessageHub : HubCore {
    typedef stdext::hash_map<const char*, MessageHandler*,
                             stdext::hash_compare<const char*, TypeNameLess>,
                             HeapAllocator<std::pair<const char* const, MessageHandler*> > > HandlerMap;
    typedef std::list<std::pair<const char* const, MessageHandler*>,
                      HeapAllocator<std::pair<const char* const, MessageHandler*> > > HandlerList;
    typedef std::vector<HandlerList::iterator, HeapAllocator<HandlerList::iterator> > BucketVector;
    MessageHub(const ArenaHandle& arena, const char* name, unsigned message_bytes,
               unsigned handler_bytes, unsigned queue_length);   // 0xA6ABC0
    MessageHub(const ArenaHandle& arena, const char* name, unsigned capacity,
               unsigned queue_length);   // 0xA6AD00: 60% messages, 30% handlers
    virtual ~MessageHub();               // 0xA6AA10
    unsigned capacity;                   // +0x28: bytes of both heaps
    bool active;                         // +0x2C
    ArenaHandle arena;                   // +0x30
    MessageHeap message_heap;            // +0x34: messages are allocated here
    BlockHeap handler_heap;              // +0xB0: handlers are allocated here
    MessageQueue queue;                  // +0x120
    int pad1c0;
    HandlerMap handlers;                 // +0x1C4
    int pending;                         // +0x1F4: messages queued and not yet handled
    WaitEvent wake;                      // +0x1F8
    void free_message(Message* message)
    {
        if (message) {
            message->~Message();
            message_heap.free(message);
        }
    }
    void discard_next();                 // 0xA6A830
    void discard_all();                  // 0xA6A880
    void pump();                         // 0xA6A8F0
    void unbind(const char* type);       // 0xA6A9A0
    void bind(const char* type, MessageHandler* handler); // 0xA6AB30
};
// Engine-heap trees whose node helpers live in this range (0xA6BD50-0xA6BFA0).
#include <set>
#include <map>
struct PhysIsland;
struct NeonObject;
struct SmallString {                 // as in neon.h
    int pad0;
    char* data;                      // +0x04
};
// Orders owned names by their text (as in b2B.h).
struct NameLess {
    bool operator()(const SmallString* a, const SmallString* b) const
    {
        return neon_strcmp(a->data, b->data) < 0;
    }
};
// A set of islands (decrement 0xA6BD50, node 0xA6BDB0).
typedef std::set<PhysIsland*, std::less<PhysIsland*>, HeapAllocator<PhysIsland*> > IslandSet;
// Objects looked up by name (lower bound 0xA6BE00, nodes 0xA6BE50/0xA6BF50, copy 0xA6BEA0/0xA6BFA0).
typedef std::map<SmallString*, NeonObject*, NameLess,
                 HeapAllocator<std::pair<SmallString* const, NeonObject*> > > NameMap;
#endif
