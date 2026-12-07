// 0x00A91D10: creates a node of the fixed type through the factory and finishes it; a node that
// is not ready or fails to finish is deleted. The status goes to the optional out pointer.
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3B.h"

LoadedNode* NodeFactory::load(int key, int* status_out)
{
    int status = 0;
    LoadedNode* node = create(&g_loaded_node_type, key, &status);
    if (node) {
        if (!node->ready) {
            delete node;
            node = 0;
            status = 13;
        } else {
            status = finish(node);
            if (status != 0) {
                delete node;
                node = 0;
            }
        }
    }
    if (status_out)
        *status_out = status;
    return node;
}
