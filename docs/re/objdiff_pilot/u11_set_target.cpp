// AI control target setter: stores one of eight targets, negating target 6.
//
// DRIG objdiff pilot unit u11: original grid.exe 0x00996240. Written from the
// verified behaviour (Rust port: grid-tools ai_driver.rs (in controls)), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
void AiTargets::set_target(int index, float v) { if (index == 6) v *= -1.0f; value[index] = v; }
