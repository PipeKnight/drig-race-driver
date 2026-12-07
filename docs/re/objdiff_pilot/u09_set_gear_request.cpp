// Gear request setter: ignores request 9 while the car's gear lock is set, otherwise stores it.
//
// DRIG objdiff pilot unit u09: original grid.exe 0x0098E190. Written from the
// verified behaviour (Rust port: grid-tools source_vehicle/assists.rs (in stage_driver)), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
void set_gear_request(AssistsCar* car, int gear) { if (car->locked && gear == 9) return; car->gear_request = gear; }
