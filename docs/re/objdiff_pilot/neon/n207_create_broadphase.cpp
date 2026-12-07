// 0x00AD8FA0: creates the world's 0x14-byte SimBroadphase on the creation context's heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

template SimBroadphase* create_subsystem<SimBroadphase>(const SimDesc* const& desc, Context* ctx);
