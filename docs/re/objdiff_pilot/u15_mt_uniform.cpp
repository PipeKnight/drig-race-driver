// Mersenne Twister uniform float in [lo, hi).
//
// DRIG objdiff pilot unit u15: original grid.exe 0x00A683B0. Written from the
// verified behaviour (Rust port: grid-tools career/field.rs uniform), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 87.50% (the scale constant compiles as double here, float in the original).
#include "pilot.h"
float Mt::uniform(float lo, float hi) { return (float)next() * 2.3283064e-10f * (hi - lo) + lo; }
