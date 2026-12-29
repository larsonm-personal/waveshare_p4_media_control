#pragma once
#include <puck.h>
#include <scenes/scene_target.h>
#include <shortcuts.h>
#include <functional>
#include <map>
#include <puck_transport.hpp>

namespace sim {
// These are display choices, never executable commands.
struct HandsetChoice {
    std::string id, label, assignment;
};
using HandsetMenu = std::map<std::string, std::vector<HandsetChoice>>;

// One editor for touch, the wheel and Webmin. A draft has no equipment
// callback. Its only side effect is a confirmed settings write.
class ShortcutMenu {
public:
    using LoadKeys = std::function<HandsetMenu()>;
    using Save = std::function<bool(const page_config::Shortcuts&)>;
    void configure(puck::abi::Session& owner, puck::Face& face, const SceneSet& room,
                   const page_config::Shortcuts& shortcuts, Save save, bool canListen = true,
                   LoadKeys loadKeys = {});
    bool press(puck::Face& face, puck::Key key, puck::Millis now);
    bool capture(puck::Face& face, page_config::Trigger trigger);
    void control(puck::Face& face, bool down, puck::Millis now);
    void guide(puck::Face& face, bool open);
    bool tick(puck::Face& face, puck::Millis now);
    puck::Millis remaining(puck::Millis now) const {
        return page.stage == PK_EDITING_LISTEN && page.deadline > now ? page.deadline - now : 0;
    }
    void install(const page_config::Shortcuts& shortcuts);
    const page_config::HomeButton* find(puck::abi::Session& owner, const puck::Face& face,
                                        page_config::Trigger trigger) const;
    void close(puck::Face& face);

private:
    struct Category {
        std::string label;
        std::vector<page_config::HomeButton> items;
    };
    std::vector<Category> actions;
    LoadKeys loadHandsets;
    HandsetMenu handsets;
    const HandsetChoice* choice(const page_config::HandsetPress& ref) const;
    void addHandsets(const puck::Face& face);
    std::array<std::string, 4> sceneLabels;
    std::map<std::string, std::string> switchNames, sceneNames;
    std::string describe(const page_config::HomeButton& binding) const;
    page_config::Shortcuts bindings;
    Save commit;
    bool listeningAvailable = false;
    // Borrow the dial owner. The page is a read-only render result.
    puck::abi::Session* session = nullptr;
    std::vector<uint16_t> codes;
    PkShortcutPage page{};
    puck::View previous = puck::View::settings;
    puck::ListWindow previousList;
    page_config::Shortcut draft() const;
    void indexKeys();
    bool input(puck::Face& face, uint32_t event, uint32_t value = 0, puck::Millis now = 0);
    void show(puck::Face& face);
};
} // namespace sim
