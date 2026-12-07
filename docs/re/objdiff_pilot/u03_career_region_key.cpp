// Career region key: the locale-key component of region 0..4, null outside that range.
//
// DRIG objdiff pilot unit u03: original grid.exe 0x0062C1D0. Written from the
// verified behaviour (Rust port: grid-tools career/data.rs), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 37.50% (the original sets the null result first and branches over the load).
#include "pilot.h"
const char* career_region_key(unsigned index) { if (index > 4) return 0; return g_career_region_keys[index]; }
