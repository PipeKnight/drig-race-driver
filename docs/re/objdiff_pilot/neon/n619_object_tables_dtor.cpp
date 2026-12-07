// 0x00A6C7D0: destroys the object tables: releases every object and group, then the four trees
// in reverse order of declaration.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2B.h"

ObjectTables::~ObjectTables()
{
    clear();
    clear_groups();
}
