// Sponsor slot from a flat index: index 0 is the primary slot, the rest are secondary slots counted from 0.
//
// DRIG objdiff pilot unit u10: original grid.exe 0x004CB690. Written from the
// verified behaviour (Rust port: grid-tools career/state.rs SPONSOR_SLOTS), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 39.91% (branch layout differs).
#include "pilot.h"
void __stdcall sponsor_slot_from_index(SponsorSlot* out, unsigned index)
{
    if (index < 1) { out->primary = true; out->index = index; }
    else { out->primary = false; out->index = index - 1; }
}
