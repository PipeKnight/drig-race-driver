// Type test: true when the object exists and its virtual type() returns 11.
//
// DRIG objdiff pilot unit u07: original grid.exe 0x00958310. Written from the
// verified behaviour (Rust port: grid-tools drift.rs split_contacts), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 98.75% (the original returns the bool in al only).
#include "pilot.h"
bool is_type_11(Typed* object) { return object && object->type() == 11; }
