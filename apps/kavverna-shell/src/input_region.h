#pragma once

#include <QtGui/QRegion>
#include <QtGui/QWindow>

namespace kavverna {

// An empty mask means the whole window takes input, so the flag is what says "none", and the
// mask is set before the flag is cleared so there is never a moment with neither.
inline void takeClicksWithin(QWindow* window, int x, int y, int width, int height)
{
    if (width <= 0 || height <= 0) {
        window->setFlag(Qt::WindowTransparentForInput, true);
        window->setMask(QRegion());
        return;
    }
    window->setMask(QRegion(x, y, width, height));
    window->setFlag(Qt::WindowTransparentForInput, false);
}

}
