// 0x00A6C3E0: looks a group up by its name in the object tables' group map (+0x4C, b2B.h); null
// when no group has that name. The key is a temporary owned name with a four-byte inline buffer.
// The map is spelled as b2A.h's NameMap, whose find (0xA6D190) the original shares.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#define B2A_STL
#include "b2A.h"  // the name map type as b2A spells it (HeapAllocator, 0xA6BE00-0xA6BFA0)

bool __stdcall str_copy(char* to, const char* from, int size); // 0xA66940

// An owned name with a small inline buffer; `pad0` of the map's key type is its capacity.
struct TempName : SmallString {
    HeapAlloc alloc;                                // +0x08
    char local[4];                                  // +0x0C
    TempName(const HeapAlloc& a, const char* text)
    {
        pad0 = 1;
        data = local;
        str_copy(data, 0, 1);
        alloc = a;
        assign(text);
    }
    ~TempName() { if (data && data != local) alloc.heap->free(data); }
    void reserve(unsigned size);                    // 0xA7D1E0
    void assign(const char* text)
    {
        reserve(neon_strlen(text) + 1);
        str_copy(data, text, pad0);
    }
};

struct ObjectTables {                               // b2B.h; only the fields used here
    HeapAlloc alloc;                                // +0x00
    char pad04[0x48];
    NameMap groups;                                 // +0x4C
    NeonObject* find_group(const char* name);
};

NeonObject* ObjectTables::find_group(const char* name)
{
    NeonObject* found = 0;
    TempName key(alloc, name);
    NameMap::iterator it = groups.find(&key);
    if (it != groups.end())
        found = it->second;
    return found;
}
