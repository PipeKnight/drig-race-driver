// 0x00AB7E50: constructor of a platform slot pool: copies the allocator,
// takes its nesting level from the parent pool, sizes itself (0xAB7340),
// allocates 16-byte aligned 0x12D0-byte slots, clears each slot's in-use
// word and finishes setup (0xAB7100).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (89%): the original reloads parent from the object after the stores
// and aligns the clearing loop; this build forwards the argument instead.

class Allocator
{
public:
    virtual ~Allocator();
    virtual void release();
    virtual void* allocate(unsigned size, int alignment);
};

struct AllocRef
{
    Allocator* allocator;
};

struct PoolSlot
{
    char data[0x12C0];
    int in_use; // +0x12C0
    int reserved[3];
};

class SlotPool
{
public:
    SlotPool(const AllocRef& alloc, SlotPool* parent, int flags);
    int level_of(); // 0xA7D700
    void size_slots(); // 0xAB7340
    void finish_setup(); // 0xAB7100

    AllocRef alloc;      // +0x00
    SlotPool* parent;    // +0x04
    int head;            // +0x08
    int tail;            // +0x0C
    int free_head;       // +0x10
    int free_tail;       // +0x14
    int used;            // +0x18
    int pending;         // +0x1C
    PoolSlot* slots;     // +0x20
    unsigned slot_count; // +0x24
    int flags;           // +0x28
    unsigned capacity;   // +0x2C
    int level;           // +0x30
    int cursor;          // +0x34
    char tables[0x190];
    int extra;           // +0x1C8
};

SlotPool::SlotPool(const AllocRef& a, SlotPool* p, int f)
    : alloc(a), parent(p), head(0), tail(0), free_head(0), free_tail(0), used(0), pending(0), slots(0), slot_count(0), flags(f), capacity(0), cursor(0), extra(0)
{
    if (parent)
        level = parent->level_of() + 1;
    else
        level = 1;
    size_slots();
    slot_count = capacity;
    slots = (PoolSlot*)alloc.allocator->allocate(capacity * sizeof(PoolSlot), 16);
    for (unsigned i = 0; i < slot_count; ++i)
        slots[i].in_use = 0;
    finish_setup();
}
