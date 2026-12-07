// Mersenne Twister constructor: seeds the state with an odd LCG sequence and forces a refill on the first draw.
//
// DRIG objdiff pilot unit u17: original grid.exe 0x00A68440. Written from the
// verified behaviour (Rust port: grid-tools series.rs Mt), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
Mt::Mt(unsigned seed)
{
    state[0] = seed | 1;
    for (int i = 1; i < 624; ++i) state[i] = state[i - 1] * 69069;
    index = 624;
}
