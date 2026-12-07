// 0x00AB1C80: BlobCache destructor: frees the memory of every entry and drops it from the map.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3D.h"

BlobCache::~BlobCache()
{
    BlobMap::iterator it = entries.begin();
    while (it != entries.end()) {
        Heap* h = heap;
        void* data = it->second.data;
        h->free(data);
        BlobMap::iterator next = entries.erase(it);
        it = next;
    }
}
