#pragma once
#include <portal.h>
#include <denon/avr.h>
#include <sequence.h>
#include "updates/session.h"
namespace puck {
struct Face;
class FaceView;
} // namespace puck

namespace maintenance::webmin {
extern local_admin::Portal portal;
struct Display {
    const puck::Face* snapshot{};
    const puck::Face* live{};
    const denon::Reading* receiver{};
    const av::State* outlets{};
    av::Millis now{};
    puck::FaceView* view{};
    void (*rotate)(int){};
    bool control{};
    std::string vectors;
};
extern Display display;
bool open(const local_admin::Credentials& credentials, local_admin::Portal::Bytes cert,
          local_admin::Portal::Bytes key, const std::string& css);
void close();
Screen finishUpload();
Screen finishEdit();
void draw(Screen shown, bool details);
bool refresh(Screen shown);
extern int loginStatus;
} // namespace maintenance::webmin
