// Contact slot constructor: enables the slot and clears its counters, scalars and both vectors.
//
// DRIG objdiff pilot unit u20: original grid.exe 0x00B0ECE0. Written from the
// verified behaviour (Rust port: grid-world contact_groups.rs EMPTY_CONTACT), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 69.13% (the original zeroes the vectors with movss stores).
#include "pilot.h"
Contact::Contact()
{
    enabled = true;
    flag0f = true;
    set_active(1);
    f3c = 0.0f; f38 = 0.0f;
    a28 = 0; a2c = 0; a30 = 0; a34 = 0;
    b70 = false;
    Vec4 zero = { 0.0f, 0.0f, 0.0f, 0.0f };
    v50 = zero; v60 = zero;
}
