// 0x00AD9010: creates the world's 0xC30-byte SimContacts on the creation context's heap.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1B.h"

template SimContacts* create_subsystem<SimContacts>(const SimDesc* const& desc, Context* ctx);
