// Total reputation: the sum of the five per-region reputation counters.
//
// DRIG objdiff pilot unit u01: original grid.exe 0x0062C4A0. Written from the
// verified behaviour (Rust port: grid-tools career/state.rs total_reputation), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
int CareerReputation::total_reputation() const { return rep[4] + rep[3] + rep[2] + rep[1] + rep[0]; }
