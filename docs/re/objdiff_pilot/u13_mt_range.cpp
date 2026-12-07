// Mersenne Twister integer range [lo, hi): hi when the range is empty.
//
// DRIG objdiff pilot unit u13: original grid.exe 0x00A683E0. Written from the
// verified behaviour (Rust port: grid-tools series.rs range), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 54.74% (register allocation and branch layout differ).
#include "pilot.h"
unsigned Mt::range(unsigned lo, unsigned hi) { if (lo == hi) return hi; return next() % (hi - lo) + lo; }
