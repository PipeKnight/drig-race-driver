// 0xB764B0: a __stdcall factory listed in a .rdata table (0xD424CC). It allocates a
// 0x34-byte object from the context's heap (virtual slot 2, alignment 1) and runs its
// constructor (0xB74B20); if the constructor throws, the memory goes back through the
// matching placement delete (0xA66E50).
// Hand-written for the objdiff matching trial (docs/re/OBJDIFF_PILOT.md).
#include <stddef.h>
#include "neon.h"

class Heap {
public:
    virtual void v0();
    virtual void v1();
    virtual void* alloc(size_t size, int align);     // slot 2
};

struct Context {
    Heap* heap;
};

inline void* operator new(size_t size, Context* ctx, int align) { return ctx->heap->alloc(size, align); }
void operator delete(void* p, Context* ctx, int align);   // 0xA66E50

class Resource {
public:
    Resource(int a, int b, Context* ctx);            // 0xB74B20
    char pad0[0x34];
};

Resource* __stdcall create_resource(int a, int b, Context* ctx)
{
    return new (ctx, 1) Resource(a, b, ctx);
}
