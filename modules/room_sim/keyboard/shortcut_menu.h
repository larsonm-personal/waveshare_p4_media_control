#pragma once
#include <puck.h>
#include <scenes/scene_target.h>
#include <shortcuts.h>
#include <functional>
#include <map>

namespace sim {
// One editor for touch, the wheel and Webmin. A draft has no equipment
// callback. Its only side effect is a confirmed settings write.
class ShortcutMenu {
public:
    using Save = std::function<bool(const page_config::Shortcuts&)>;
    void configure(puck::Face& face, const SceneSet& room, const page_config::Shortcuts& shortcuts, Save save,
                   bool canListen = true);
    bool press(puck::Face& face, puck::Key key, puck::Millis now);
    bool capture(puck::Face& face, page_config::Trigger trigger);
    void control(puck::Face& face, bool down, puck::Millis now);
    void guide(puck::Face& face, bool open);
    bool tick(puck::Face& face, puck::Millis now);
    puck::Millis remaining(puck::Millis now) const { return until > now ? until - now : 0; }
    const page_config::Shortcuts& saved() const { return bindings; }
    void close(puck::Face& face);

private:
    enum class Step {
        list,
        edit,
        trigger,
        listen,
        modifier,
        group,
        key,
        device,
        action,
        conflict,
        review,
        remove,
        guide
    };
    struct Category {
        std::string label;
        std::vector<page_config::HomeButton> items;
    };
    std::vector<Category> actions;
    std::array<std::string, 4> sceneLabels;
    std::map<std::string, std::string> switchNames, sceneNames;
    std::string describe(const page_config::HomeButton& binding) const;
    page_config::Shortcuts bindings;
    Save commit;
    bool listeningAvailable = false;
    Step step = Step::list;
    puck::View previous = puck::View::settings;
    puck::ListWindow previousList;
    puck::Millis guideAt = 0, until = 0;
    std::size_t editing = 0, duplicate = 0, group = 0;
    page_config::Shortcut draft{};
    void show(puck::Face& face, Step next);
    void choose(puck::Face& face, std::size_t row, puck::Millis now);
    void review(puck::Face& face);
    void back(puck::Face& face);
    void save(puck::Face& face);
};
} // namespace sim
