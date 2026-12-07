// Additional ground clearance setter: stores the value in the global the route and body code read.
//
// DRIG objdiff pilot unit u05: original grid.exe 0x00997280. Written from the
// verified behaviour (Rust port: grid-tools route.rs additional_ground_clearance), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
void set_additional_ground_clearance(float value) { g_additional_ground_clearance = value; }
