// 0x00AB2650: erases a range of the blob map; the whole range clears the tree at once (STL erase).
// Hand-written for the objdiff 5% push (docs/re/OBJDIFF_PILOT.md).
#include "b3D.h"

typedef BlobMap::_Mybase BlobTree;
template BlobTree::iterator BlobTree::erase(BlobTree::iterator, BlobTree::iterator);
