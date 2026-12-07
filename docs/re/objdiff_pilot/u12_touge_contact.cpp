// Touge contact: records the first contact speed once and marks the run touched, not cleared.
//
// DRIG objdiff pilot unit u12: original grid.exe 0x00631210. Written from the
// verified behaviour (Rust port: grid-tools touge.rs contact), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
void TougeContact::contact()
{
    if (first_contact <= 0.0) { first_contact = vehicle->speed; touched = true; cleared = false; }
}
