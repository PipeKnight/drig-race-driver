// 0x00AD9C60: rebuilds the map from table slots to item positions: clears every slot, then
// writes each item's position into the slot its key resolves to.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (97.87%): the key goes through eax and the slot store copies the base to ecx first.
#define _SECURE_SCL 0
#include <vector>

struct IndexTable {
    unsigned slot_of(void* key);     // 0xB5AA80
};

struct IndexedItem {
    char pad0[0xC];
    void* key;                       // +0xC
};

struct IndexMap {
    char pad0[0x10];
    std::vector<IndexedItem*> items; // +0x10
    std::vector<unsigned> slots;     // +0x20
    void rebuild(IndexTable* table);
};

void IndexMap::rebuild(IndexTable* table)
{
    unsigned count = items.size();
    for (unsigned i = 0; i < count; ++i)
        *(slots.begin() + i) = 0xFFFFFFFF;
    for (unsigned i = 0; i < count; ++i) {
        unsigned slot = table->slot_of((*(items.begin() + i))->key);
        if (slot < slots.size())
            *(slots.begin() + slot) = i;
    }
}
