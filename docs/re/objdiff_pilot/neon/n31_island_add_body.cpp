// 0xA7D800: adds a body to an island's ordered body set (a set insert at +0x04 that
// answers an iterator/inserted pair), but only when the body agrees to join it.
#include <utility>

struct SetNode;
class PhysIsland;

class IslandBody {
public:
    bool can_join(PhysIsland* island);               // 0xB25250
};

struct BodySet {
    std::pair<SetNode*, bool> insert(IslandBody* const& body);   // 0xB259B0
};

class PhysIsland {
public:
    int id;
    BodySet bodies;                                  // +0x04
    void add(IslandBody* body);
};

void PhysIsland::add(IslandBody* body)
{
    if (body->can_join(this)) {
        IslandBody* key = body;
        bodies.insert(key);
    }
}
