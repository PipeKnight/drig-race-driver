// Final-boundary reset action constructor: stores the car and the reverse flag.
//
// DRIG objdiff pilot unit u18: original grid.exe 0x007E1110. Written from the
// verified behaviour (Rust port: grid-tools reset_line_crossing.rs), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
FinalBoundaryReset::FinalBoundaryReset(int c, bool r) : car(c), reverse(r) {}
