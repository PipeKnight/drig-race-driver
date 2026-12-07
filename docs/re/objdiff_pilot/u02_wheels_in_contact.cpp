// Wheels in contact: true while the vehicle's wheel-contact word is non-zero.
//
// DRIG objdiff pilot unit u02: original grid.exe 0x00990FC0. Written from the
// verified behaviour (Rust port: grid-tools source_vehicle.rs wheels_in_contact), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
bool wheels_in_contact(const VehicleContacts* v) { return v->contacts != 0; }
