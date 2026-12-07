// 0x00A75530: creates the 0x800-byte SimWorld on the creation context's heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template SimWorld* create_subsystem<SimWorld>(const SimDesc* const& desc, Context* ctx);
