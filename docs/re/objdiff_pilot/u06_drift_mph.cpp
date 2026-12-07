// Drift speed in mph from metres per second (m/s -> km/h -> miles).
//
// DRIG objdiff pilot unit u06: original grid.exe 0x00A7DE00. Written from the
// verified behaviour (Rust port: grid-tools drift.rs mph), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 60.00% (the constants compile as double here, float in the original).
#include "pilot.h"
float __stdcall drift_mph(float metres_per_second) { return metres_per_second * 3600.0f * 0.001f * 0.62137121f; }
