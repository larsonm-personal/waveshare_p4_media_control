#pragma once
#include "core/matcher.hpp"
#include <functional>
#include <string>
#include <vector>

namespace irpicker {
struct Capture {
    std::string name;
    std::vector<uint32_t> timings; // Alternating marks/spaces, positive microseconds.
    bh::Btn demoButton = bh::Btn::None;
};

struct Database {
    bh::Index index;
    std::vector<Capture> captures;
    bool demo = false;
    std::function<std::vector<Capture>()> readCaptures;
};

Database example();

// A receive-only presentation of Beamhound's questions, independent of the display.
class Picker {
public:
    explicit Picker(Database db);
    Picker(const Picker&) = delete;
    Picker& operator=(const Picker&) = delete;

    enum class Action {
        none,
        power,
        brands,
        initial,
        brand,
        refresh,
        capture,
        option,
        other,
        skip,
        missing,
        shortlist,
        inspect,
        restart,
        buttons,
        filter,
        clearFilters
    };
    struct Row {
        std::string title, note;
        Action action = Action::none;
        uint32_t id = 0;
    };
    const std::string& title() const { return title_; }
    const std::vector<Row>& rows() const { return rows_; }
    bool choose(size_t index);
    bool back();

private:
    void home();
    void brands(const std::string& initial = {});
    bool rawOnly(uint32_t id) const;
    void captures(bool power);
    void answer(const Row& row);
    void ask(const std::string& note = {});
    void shortlist();
    void buttons();
    void inspect(uint32_t id);
    std::string count() const;
    void page(std::string pageTitle);

    Database db_;
    bh::Matcher match_;
    bh::Question question_;
    std::vector<bh::Btn> wanted_;
    std::string title_;
    std::vector<Row> rows_;
    std::vector<Row> history_;
};
} // namespace irpicker
