// 0x00B26160: factory for an empty value table scene node.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
// Fuzzy (byte-identical): only the exception handler relocation differs; the linker folded
// it with create_collision_node's identical handler (ICF).
#include "b1C.h"

SceneNodeBase* create_value_table(int type, int parent)
{
    return new ValueTable(type, parent);
}
