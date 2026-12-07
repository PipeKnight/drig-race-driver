// 0xA6C120: free every object of three owning trees through the owner's allocator, then empty the
// trees.
#define _SECURE_SCL 0
#include "neon.h"
#include <map>
#include <set>
#include <functional>

struct ObjectTables {
    typedef std::map<SmallString*, NeonObject*, std::less<SmallString*>,
                     NeonAllocator<std::pair<SmallString* const, NeonObject*> > > NamedMap;
    typedef std::set<NeonObject*, std::less<NeonObject*>, NeonAllocator<NeonObject*> > ObjectSet;
    typedef std::map<NeonObject*, int, std::less<NeonObject*>,
                     NeonAllocator<std::pair<NeonObject* const, int> > > KeyedMap;
    IAllocator* alloc;               // +0x00
    KeyedMap keyed;                  // +0x04
    ObjectSet owned;                 // +0x1C
    NamedMap named;                  // +0x34
    void clear();
};

void ObjectTables::clear()
{
    for (NamedMap::iterator it = named.begin(); it != named.end(); ++it) {
        if (SmallString* name = it->first) {
            name->~SmallString();
            alloc->free(name);
        }
        if (NeonObject* object = it->second) {
            object->~NeonObject();
            alloc->free(object);
        }
    }
    named.clear();
    for (ObjectSet::iterator it = owned.begin(); it != owned.end(); ++it) {
        if (NeonObject* object = *it) {
            object->~NeonObject();
            alloc->free(object);
        }
    }
    owned.clear();
    for (KeyedMap::iterator it = keyed.begin(); it != keyed.end(); ++it) {
        if (NeonObject* object = it->first) {
            object->~NeonObject();
            alloc->free(object);
        }
    }
    keyed.clear();
}
