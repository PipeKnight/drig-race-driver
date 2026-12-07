// Database column read: the double at an index, 0.0 when the column is empty or the index is out of range.
//
// DRIG objdiff pilot unit u16: original grid.exe 0x00826700. Written from the
// verified behaviour (Rust port: grid-tools career/rules.rs prize), then shaped against the objdiff
// instruction diff. MSVC 8.0 SP1 /O2 /arch:SSE2 /fp:fast: 97.35%.
#include "pilot.h"
double DbColumn::value_or_zero(unsigned index) const
{
    double r = 0.0;
    if (values.first && index < (unsigned)(values.last - values.first)) r = values.first[index];
    return r;
}
