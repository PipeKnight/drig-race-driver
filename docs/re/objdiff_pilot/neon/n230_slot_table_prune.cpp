// 0x00ADAB50: removes unbound entries from a slot table, keeping at least one entry.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define _SECURE_SCL 0
#include <vector>
#include "b1B.h"

struct SlotBuffer {
    int pad0;
    void* data;            // +0x04
    Heap* heap;            // +0x08
    char inline_data[4];   // +0x0C, small-buffer storage
};

struct SlotEntry {
    Heap* heap;            // +0x00
    int slot;              // +0x04, -1 while unbound
    int pad8;
    SlotBuffer* buffer;    // +0x0C
};

struct SlotTable {
    Heap* heap;                        // +0x00
    char pad4[0xC];
    std::vector<SlotEntry*> entries;   // +0x10
    void prune();
};

void SlotTable::prune()
{
    std::vector<SlotEntry*>::iterator it = entries.begin();
    while (it != entries.end()) {
        if (entries.size() <= 1)
            return;
        SlotEntry* entry = *it;
        if (entry && entry->slot == -1) {
            if (SlotBuffer* buffer = entry->buffer) {
                if (buffer->data && buffer->data != buffer->inline_data)
                    buffer->heap->free(buffer->data);
                entry->heap->free(buffer);
            }
            entry->buffer = 0;
            heap->free(entry);
            it = entries.erase(it);
        } else {
            ++it;
        }
    }
}
