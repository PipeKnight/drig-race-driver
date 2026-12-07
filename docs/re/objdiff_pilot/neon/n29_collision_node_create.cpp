// 0xB2B4D0: factory registered by address in a node-type table: allocates a 0x38-byte
// collision node, runs the scene-node base constructor with the two arguments and clears
// the node's three shape fields.
class SceneNodeBase {
public:
    SceneNodeBase(int type, int parent);             // 0xBA0200
    virtual ~SceneNodeBase();
    char pad04[0x28];
};

class CollisionNode : public SceneNodeBase {
public:
    CollisionNode(int type, int parent) : SceneNodeBase(type, parent), shape(0), shape_count(0), user(0) {}
    void* shape;                                     // +0x2C
    int shape_count;                                 // +0x30
    void* user;                                      // +0x34
};

SceneNodeBase* create_collision_node(int type, int parent)
{
    return new CollisionNode(type, parent);
}
