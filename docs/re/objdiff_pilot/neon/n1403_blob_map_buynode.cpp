// 0x00AB1FE0: allocates a node of the blob map from the engine heap and fills it (STL _Buynode).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3D.h"

typedef BlobMap::_Mybase BlobTree;
template BlobTree::_Nodeptr BlobTree::_Buynode(BlobTree::_Nodeptr, BlobTree::_Nodeptr,
    BlobTree::_Nodeptr, const BlobTree::value_type&, char);
