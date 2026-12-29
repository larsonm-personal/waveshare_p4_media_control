#include "touch.h"

namespace puck::ui {
bool insideDial(int x, int y) {
    if (x < 0 || y < 0 || x >= diameter || y >= diameter)
        return false;
    x -= radius;
    y -= radius;
    return x * x + y * y < radius * radius;
}

} // namespace puck::ui
