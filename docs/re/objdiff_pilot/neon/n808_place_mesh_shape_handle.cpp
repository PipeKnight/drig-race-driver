// 0x00A75780: builds the MeshShapeHandle of a MeshShape at the cursor and advances the cursor.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b2D.h"

template MeshShapeHandle* construct_at<MeshShapeHandle >(MeshShape* const& object, PhysScene* const& scene, void*& cursor);
