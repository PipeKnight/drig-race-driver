// Substring search: a __stdcall wrapper over the CRT strstr.
//
// DRIG objdiff pilot unit u19: original grid.exe 0x00A66880. Written from the
// verified behaviour (Rust port: grid-tools entity_geometry.rs entity_in_event), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 100% (exact).
#include "pilot.h"
const char* __stdcall find_substring(const char* text, const char* pattern) { return strstr(text, pattern); }
