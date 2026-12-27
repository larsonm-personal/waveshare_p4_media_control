#pragma once
#include "puck.h"
#include "page_config.h"
#include <filesystem>
#include <functional>
#include <ios>
#include <map>
#include <nlohmann/json_fwd.hpp>
#include <vector>

namespace sim {
class RemoteMenu {
public:
    virtual ~RemoteMenu() = default;
    virtual void scroll(int rows) = 0;
    virtual void open(puck::Key row) = 0;
    virtual bool back() = 0;
    virtual void show(puck::Face& face) const = 0;
};

// A public catalog of labels or an explicitly opened library of private presses.
class IrBrowser final : public RemoteMenu {
public:
    explicit IrBrowser(const nlohmann::json& menu);
    static IrBrowser load(const std::filesystem::path& path);
    using Link = std::function<void(size_t, const ir_button::Button&)>;
    void enableLinking(const page_config::Definition& pages, Link save);
    void scroll(int rows) override { list.scroll(rows); }
    void open(puck::Key row) override;
    bool back() override;
    void show(puck::Face& face) const override;

private:
    struct Item {
        std::string title, note, profile;
        std::vector<Item> children;
        std::streamoff offset = -1;
        std::string button;
        bool opens() const { return offset >= 0 || !children.empty(); }
    };
    struct Step {
        int index, first;
    };
    Item root, brand;
    std::filesystem::path directory;
    std::vector<Item> recent;
    std::vector<Step> path;
    puck::ListWindow list;
    std::string revision;
    std::map<std::string, ir_button::Button> learned;
    Link link;
    std::array<std::string, 4> replacements;
    int returnRow = -1;
    bool saveFailed = false;

    static Item read(const nlohmann::json& data);
    void readLearned(const nlohmann::json& commands);
    bool canLink() const;
    void saveSlot(size_t slot);
    void loadBrand(const Item& row);
    void remember(Item button);
    const Item& current() const;
};
} // namespace sim
