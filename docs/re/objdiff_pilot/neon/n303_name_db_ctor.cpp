// 0x00B24400: constructs an empty name database.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b1C.h"

NameDb::NameDb() : current(0), record_count(0), records(0), pair_count(0), pairs(0)
{
}
