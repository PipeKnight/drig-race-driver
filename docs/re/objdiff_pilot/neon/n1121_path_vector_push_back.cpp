// 0xAAB9F0 std::vector<FixedStr<260> >::push_back
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3A.h"

typedef FixedStr<0x104> PathStr;
template void std::vector<PathStr>::push_back(const PathStr&);
