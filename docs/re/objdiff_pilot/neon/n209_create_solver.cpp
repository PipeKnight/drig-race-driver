// 0x00AD9080: creates the world's 0xF0-byte SimSolver on the creation context's heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

template SimSolver* create_subsystem<SimSolver>(const SimDesc* const& desc, Context* ctx);
