// Garage count: 1, 2 after the second-garage licence, 3 after the third-garage licences.
//
// DRIG objdiff pilot unit u14: original grid.exe 0x004DA640. Written from the
// verified behaviour (Rust port: grid-tools career/state.rs garages), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 43.70% (call order and branch layout differ).
#include "pilot.h"
int CareerGarages::garages() const
{
    int n = 1;
    if (has_third_garage_licences()) return n + 2;
    if (has_second_garage_licence()) return 2;
    return n;
}
