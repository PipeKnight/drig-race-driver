// Flashback award: the unused share of the flashbacks scaled to the full award, or the full award when none were granted.
//
// DRIG objdiff pilot unit u08: original grid.exe 0x006A22A0. Written from the
// verified behaviour (Rust port: grid-tools flashback.rs award), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 84.29% (the original loads the member into a register once).
#include "pilot.h"
int FlashbackAward::award() const { if (total > 0) return (total - used) * full / total; return full; }
