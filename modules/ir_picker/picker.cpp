#include "picker.h"
#include "button_filter.h"
#include <iterator>
#include <algorithm>
#include <map>
#include <set>
#include <stdexcept>
#include <utility>

namespace irpicker {
using Kind = bh::Question::Kind;
using std::to_string;

namespace {
std::string modelLabel(const bh::Index& ix, const bh::Remote& remote) {
    // Flipper stores each file under a folder of the same name. The index
    // joins both into the label, e.g. "Panasonic EUR7621070 Panasonic EUR7621070".
    const auto& name = ix.str(remote.model);
    const auto mid = name.size() / 2;
    if (mid && name[mid] == ' ' && name.compare(0, mid, name, mid + 1) == 0)
        return name.substr(0, mid);
    return name;
}
} // namespace

Picker::Picker(Database db) : db_(std::move(db)), match_(db_.index) {
    home();
}

void Picker::page(std::string pageTitle) {
    title_ = std::move(pageTitle);
    rows_.clear();
}

void Picker::home() {
    page(db_.demo ? "Picker demo" : "Identify remote");
    question_ = {};
    wanted_.clear();
    if (db_.captures.empty() && !db_.readCaptures)
        rows_.push_back({"No captures", "Supply a saved IR library"});
    else
        rows_.push_back(
            {"Start with Power", db_.demo ? "Simulated remote" : "Use a saved press", Action::power});
    rows_.push_back({"Choose by brand", "Without a remote", Action::brands});
    rows_.push_back({to_string(db_.index.remotes.size()) + " profiles", "Beamhound  /  Receive only"});
}

void Picker::brands(const std::string& initial) {
    page("Which brand?");
    std::map<std::string, uint32_t> ids;
    const auto& remotes = db_.index.remotes;
    std::transform(remotes.begin(), remotes.end(), std::inserter(ids, ids.end()), [this](const auto& remote) {
        return std::make_pair(std::string(db_.index.str(remote.brand)), remote.brand);
    });
    if (initial.empty() && ids.size() > 24) {
        page("Brand initials");
        std::map<std::string, int> letters;
        for (const auto& item : ids)
            ++letters[item.first.substr(0, 1)];
        for (const auto& [letter, n] : letters)
            rows_.push_back({letter, to_string(n) + (n == 1 ? " brand" : " brands"), Action::initial});
        return;
    }
    for (const auto& [name, id] : ids)
        if (initial.empty() || name.substr(0, 1) == initial)
            rows_.push_back({name, "Browse candidates", Action::brand, id});
}

void Picker::captures(bool power) {
    page(power ? "Power press" : std::string("Press ") + bh::btnLabel(question_.btn));
    if (db_.readCaptures)
        rows_.push_back({"Refresh presses", "Load new recordings", Action::refresh});
    const auto remaining = power ? "Select the Power press" : count();
    for (auto i = static_cast<uint32_t>(db_.captures.size()); i-- > 0;) {
        const auto& cap = db_.captures[i];
        if (db_.demo && cap.demoButton != (power ? bh::Btn::Power : question_.btn))
            continue;
        rows_.push_back({cap.name, remaining, Action::capture, i});
    }
    if (!power) {
        rows_.push_back({"No such button", "Keep the current candidates", Action::missing});
        rows_.push_back({"Skip question", "Try another clue", Action::skip});
        rows_.push_back({"See candidates", count(), Action::shortlist});
    }
}

bool Picker::rawOnly(uint32_t id) const {
    return db_.index.remoteSigsBegin(id) == db_.index.remoteSigsEnd(id);
}

std::string Picker::count() const {
    const auto n = match_.codesetCount();
    const auto profiles = match_.remoteCount();
    const auto label = to_string(profiles) + (profiles == 1 ? " profile" : " profiles");
    const auto& ids = match_.candidates();
    if (std::any_of(ids.begin(), ids.end(), [&](auto id) { return rawOnly(id); }))
        return label;
    return label + "  /  " + to_string(n) + (n == 1 ? " set" : " sets");
}

void Picker::ask(const std::string& note) {
    question_ = match_.next();
    const auto kind = question_.kind;
    if (kind == Kind::None || kind == Kind::PickRemote) {
        shortlist();
    } else if (kind == Kind::PressButton) {
        captures(false);
    } else if (kind == Kind::TestSend) {
        // Never treat a missing transmitter as a negative answer.
        page("Test suggested");
        rows_.push_back({bh::btnLabel(question_.btn), "Preview only  /  No IR sent"});
        rows_.push_back({"Skip test", "Ask another question", Action::skip});
        rows_.push_back({"See candidates", count(), Action::shortlist});
    } else {
        page(kind == Kind::Brand ? "Which brand?" : "Device type");
        for (uint32_t i = 0; i < question_.options.size(); ++i)
            rows_.push_back({question_.options[i], count(), Action::option, question_.values[i]});
        if (kind == Kind::Brand) {
            std::set<uint32_t> brandIds;
            const auto& candidates = match_.candidates();
            std::transform(candidates.begin(), candidates.end(), std::inserter(brandIds, brandIds.end()),
                           [this](auto id) { return db_.index.remotes[id].brand; });
            if (brandIds.size() > question_.values.size())
                rows_.push_back({"Another brand", "Exclude the listed brands", Action::other});
        }
        rows_.push_back({"Not sure", "Skip this question", Action::skip});
        rows_.push_back({"See candidates", count(), Action::shortlist});
    }
    if (!note.empty())
        rows_.insert(rows_.begin(), Row{note, "Review before using a profile"});
}

void Picker::buttons() {
    const auto list = filterButtons(db_.index, match_, wanted_);
    page(wanted_.empty() ? "Which button?" : "Second button");
    for (auto [key, n] : list.choices) {
        const auto label = to_string(n) + " of " + to_string(list.sets.size()) + " sets";
        rows_.push_back(
            {bh::btnLabel(key), "Listed in " + label, Action::filter, static_cast<uint32_t>(key)});
    }
}

void Picker::shortlist() {
    const auto& ix = db_.index;
    const auto& ids = match_.candidates();
    const auto list = filterButtons(ix, match_, wanted_);
    const bool hasRaw = std::any_of(ids.begin(), ids.end(), [&](auto id) { return rawOnly(id); });
    if (wanted_.empty()) {
        page(!hasRaw && match_.done() ? "Possible match" : "Candidates");
        rows_.push_back({count(), match_.fuzzy() ? "Raw timing similarity" : "Unverified  /  No IR sent"});
        if (!list.choices.empty())
            rows_.push_back({"Filter by button",
                             hasRaw ? "Excludes raw-only profiles" : "Choose up to two listed keys",
                             Action::buttons});
    } else {
        page("Filtered sets");
        std::string label = bh::btnLabel(wanted_[0]);
        if (wanted_.size() == 2)
            label += std::string(" and ") + bh::btnLabel(wanted_[1]);
        rows_.push_back(
            {label, to_string(list.sets.size()) + " of " + to_string(list.total) + " sets  /  Unverified"});
        if (wanted_.size() == 1 && !list.choices.empty())
            rows_.push_back({"Add a button", "Require both keys", Action::buttons});
    }
    for (auto id : list.sets) {
        const auto& r = ix.remotes[id];
        rows_.push_back(
            {modelLabel(ix, r), ix.str(r.brand) + "  /  " + bh::groupLabel(r.group), Action::inspect, id});
    }
    // Unrelated raw-only profiles share the same empty code set. Show each separately.
    if (wanted_.empty()) {
        for (auto id : ids) {
            if (!rawOnly(id))
                continue;
            const auto& r = ix.remotes[id];
            rows_.push_back(
                {modelLabel(ix, r), ix.str(r.brand) + "  /  Raw Power only", Action::inspect, id});
        }
    } else {
        rows_.push_back({"Clear filters", "Keep all previous answers", Action::clearFilters});
    }
    rows_.push_back({"Start again", "Clear answers", Action::restart});
}

void Picker::inspect(uint32_t id) {
    const auto& ix = db_.index;
    const auto& r = ix.remotes[id];
    page("Profile preview");
    rows_.push_back({modelLabel(ix, r), ix.str(r.brand) + "  /  " + bh::groupLabel(r.group)});
    rows_.push_back({"Candidate only", "No assignment or transmission"});
    if (rawOnly(id)) {
        rows_.push_back({"Raw Power only", "Compare another learned key"});
        return;
    }
    for (auto other : match_.candidates()) {
        const auto& alias = ix.remotes[other];
        if (other != id && alias.codeset == r.codeset)
            rows_.push_back({modelLabel(ix, alias), "Same set  /  " + ix.str(alias.brand)});
    }
    const auto keys = indexedButtons(ix, id);
    std::transform(keys.begin(), keys.end(), std::back_inserter(rows_),
                   [](auto key) { return Row{bh::btnLabel(key), "Indexed button"}; });
}

void Picker::answer(const Row& row) {
    switch (row.action) {
    case Action::power:
        question_ = {};
        captures(true);
        return;
    case Action::brands:
        brands();
        return;
    case Action::initial:
        brands(row.title);
        return;
    case Action::brand:
        match_.startBrand(row.id);
        break;
    case Action::capture: {
        const auto& timings = db_.captures[row.id].timings;
        if (question_.kind == Kind::None) {
            const auto result = match_.start(timings);
            if (result != bh::Matcher::StartResult::Matched) {
                page("No match");
                rows_.push_back({result == bh::Matcher::StartResult::NotDecoded ? "Unreadable press"
                                                                                : "Power not indexed",
                                 "Back to choose another press"});
                rows_.push_back({"Choose by brand", "Without a remote", Action::brands});
                return;
            }
        } else {
            std::string message;
            const bool accepted = match_.answerPress(question_.btn, timings, message);
            if (!message.empty()) {
                ask(!accepted ? "Press not matched" : "Missing button data");
                return;
            }
        }
        break;
    }
    case Action::option:
        if (question_.kind == Kind::Brand)
            match_.answerBrand(row.id);
        else
            match_.answerCategory(static_cast<bh::Group>(row.id));
        break;
    case Action::other:
        match_.answerBrandOther(question_.values);
        break;
    case Action::skip:
        match_.skip(question_);
        break;
    case Action::missing:
        match_.answerNoSuchButton(question_.btn);
        break;
    case Action::shortlist:
        shortlist();
        return;
    case Action::buttons:
        buttons();
        return;
    case Action::filter:
        wanted_.push_back(static_cast<bh::Btn>(row.id));
        shortlist();
        return;
    case Action::clearFilters:
        wanted_.clear();
        shortlist();
        return;
    case Action::inspect:
        inspect(row.id);
        return;
    default:
        return;
    }
    ask();
}

bool Picker::choose(size_t index) {
    if (index >= rows_.size() || rows_[index].action == Action::none)
        return false;
    if (rows_[index].action == Action::refresh) {
        // Saved commands are append-only. Keep earlier IDs stable for Back.
        const auto before = db_.captures.size();
        try {
            for (auto& press : db_.readCaptures()) {
                auto same = [&](const Capture& known) { return known.name == press.name; };
                if (std::none_of(db_.captures.begin(), db_.captures.end(), same))
                    db_.captures.push_back(std::move(press));
            }
            captures(question_.kind == Kind::None);
            rows_.front().note = before == db_.captures.size() ? "No new presses" : "Newest press first";
        } catch (const std::exception&) {
            rows_[index].note = "Cannot read the library";
        }
        return false; // Refreshed this page in place.
    }
    if (rows_[index].action == Action::restart) {
        history_.clear();
        home();
    } else {
        history_.push_back(rows_[index]);
        answer(history_.back());
    }
    return true;
}

bool Picker::back() {
    if (history_.empty())
        return false;
    history_.pop_back();
    // Matcher::undo tracks narrowing, but skips and browsing also need a Back step.
    home();
    for (const auto& row : history_)
        answer(row);
    return true;
}
} // namespace irpicker
