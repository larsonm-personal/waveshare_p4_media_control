#include "picker.h"
#include "button_filter.h"
#include "core/builder.hpp"
#include <algorithm>
#include <filesystem>
#include <iostream>
#include <map>
#include <stdexcept>
#include <utility>

namespace {
using irpicker::Picker;

void pick(Picker& picker, const std::string& title) {
    const auto& rows = picker.rows();
    for (size_t i = 0; i < rows.size(); ++i)
        if (rows[i].title == title && picker.choose(i))
            return;
    throw std::runtime_error("Missing " + title + " under " + picker.title());
}

void check(bool ok, const char* reason) {
    if (!ok)
        throw std::runtime_error(reason);
}

void exercise() {
    auto db = irpicker::example();
    db.demo = false;
    db.captures.push_back({"Noise", {500, 500, 500}});
    db.captures.push_back({"Wrong remote", bh::encode({bh::Proto::NEC, 0x11, 53}).timings});
    auto fresh = irpicker::example();
    fresh.demo = false;
    auto presses = std::move(fresh.captures);
    fresh.captures.clear();
    fresh.readCaptures = [&] { return presses; };
    Picker recording(std::move(fresh));
    pick(recording, "Start with Power");
    recording.choose(0); // Refresh.
    pick(recording, "Sample Power");
    recording.choose(0);
    pick(recording, "Sample Vol +");
    check(recording.title() == "Device type" && recording.back(), "Preserve answers during refresh");
    check(recording.rows().size() == 6, "Do not duplicate a reloaded press");

    auto empty = irpicker::example();
    empty.index.sigs.clear();
    empty.index.buildDerived();
    for (auto& r : empty.index.remotes)
        r.codeset = 0;
    Picker raw(std::move(empty));
    pick(raw, "Choose by brand");
    pick(raw, "Aster");
    check(raw.title() == "Candidates" && raw.rows().size() == 9, "Keep raw-only profiles separate");

    Picker picker(std::move(db));
    pick(picker, "Start with Power");
    pick(picker, "Noise");
    check(picker.title() == "No match" && picker.back(), "Unrecognized Power");
    pick(picker, "Wrong remote");
    check(picker.title() == "No match" && picker.back(), "Unrelated Power");
    pick(picker, "Sample Power");
    pick(picker, "Noise");
    check(picker.title() == "Press Vol +" && picker.back(), "Retry a bad capture");
    pick(picker, "Skip question");
    check(picker.title() == "Device type" && picker.back(), "Undo skip");
    pick(picker, "Sample Vol +");
    pick(picker, "TV");
    pick(picker, "Aster");
    check(picker.title() == "Possible match", "Identification");
    pick(picker, "Start again");
    check(!picker.back(), "Restart");
    pick(picker, "Choose by brand");
    pick(picker, "Aster");
    pick(picker, "TV");
    check(picker.title() == "Test suggested", "No remote should require another clue");
    pick(picker, "Skip test");
    check(picker.back() && picker.title() == "Test suggested", "Undo skipped transmission");
    pick(picker, "See candidates");
    check(picker.rows().front().title == "4 profiles  /  3 sets", "No implicit negative answer");
    pick(picker, "Filter by button");
    check(picker.rows().size() == 2 && picker.rows().front().note == "Listed in 2 of 3 sets",
          "Count aliases once and omit shared keys");
    pick(picker, "Play");
    pick(picker, "Add a button");
    check(picker.rows().size() == 1 && picker.rows().front().note == "Listed in 1 of 2 sets",
          "Use the reduced list for the second key");
    pick(picker, "Menu");
    check(picker.rows().size() == 4 && picker.rows()[1].title == "Panel 100", "Both keys on one set");
    pick(picker, "Panel 100");
    check(picker.rows()[2].title == "Panel 100S" && picker.back(), "Filtered aliases");
    pick(picker, "Clear filters");
    check(picker.rows().front().title == "4 profiles  /  3 sets", "Keep the original answers");
    check(picker.back() && picker.rows().front().title == "Play and Menu", "Undo clear");
    pick(picker, "Start again");
    pick(picker, "Choose by brand");
    pick(picker, "Aster");
    pick(picker, "TV");
    pick(picker, "See candidates");
    check(picker.title() == "Candidates", "Restart clears filters");

    // A second encoding of a key counts once. Raw-only models have unknown keys.
    auto mixed = irpicker::example();
    auto& ix = mixed.index;
    ix.sigs.push_back({bh::canonicalKey({bh::Proto::NEC, 0x53, 52}), 4, bh::Btn::Play});
    ix.sigs.erase(std::remove_if(ix.sigs.begin(), ix.sigs.end(), [](auto sig) { return sig.remote == 8; }),
                  ix.sigs.end());
    ix.buildDerived();
    bh::Matcher match(ix);
    match.startBrand(1);
    match.answerCategory(bh::Group::TV);
    const auto list = irpicker::filterButtons(ix, match);
    check(list.total == 2 && list.choices.size() == 1 && list.choices.at(bh::Btn::Menu) == 1,
          "Ignore raw-only profiles and repeated keys");
    check(irpicker::filterButtons(ix, match, {bh::Btn::Menu}).sets.size() == 1 && match.remoteCount() == 4,
          "Keep filter state separate from matcher evidence");
}

// Compare a pair against each key alone within the same brand and device type.
void surveyButtons(const std::string& path) {
    bh::Index ix;
    std::string error;
    if (!ix.load(path, error))
        throw std::runtime_error(error);
    std::set<std::pair<uint32_t, bh::Group>> groups;
    for (const auto& r : ix.remotes)
        if (r.group != bh::Group::Unknown)
            groups.emplace(r.brand, r.group);
    int eligible = 0, single = 0, pair = 0;
    bh::Matcher match(ix);
    for (auto [brand, group] : groups) {
        match.startBrand(brand);
        match.answerCategory(group);
        const auto all = irpicker::filterButtons(ix, match);
        if (all.total < 2)
            continue;
        ++eligible;
        if (all.choices.empty())
            continue;
        ++single;
        for (auto [first, n] : all.choices) {
            if (n < 2)
                continue;
            const auto reduced = irpicker::filterButtons(ix, match, {first});
            if (std::any_of(reduced.choices.begin(), reduced.choices.end(),
                            [&](auto choice) { return choice.second < all.choices.at(choice.first); })) {
                ++pair;
                break;
            }
        }
    }
    std::cout << eligible << " brand/type lists with multiple decoded sets, " << single
              << " narrowed by a button, " << pair << " narrowed further than either key alone\n";
}

// Optional local database rehearsal. Only signal timings from the database itself are used.
void survey(const std::filesystem::path& folder) {
    bh::Index ix;
    bh::BuildReport report;
    if (!bh::buildIndex(folder.string(), ix, report))
        throw std::runtime_error(report.error);
    std::cout << report.files << " files, " << ix.remotes.size() << " indexed, " << report.powerDecoded
              << " decoded power, " << report.powerRaw << " raw power only, " << report.skippedNoPower
              << " missing power, " << report.skippedUniversal << " universal\n";
    std::map<std::string, int> indexed, empty, recovered;
    for (uint32_t i = 0; i < ix.remotes.size(); ++i) {
        const auto& remote = ix.remotes[i];
        const auto& brand = ix.str(remote.brand);
        ++indexed[brand];
        if (ix.remoteSigsBegin(i) == ix.remoteSigsEnd(i))
            ++empty[brand];
        const auto path = folder / ix.str(remote.path);
        for (const auto& button : bh::loadIrFile(path.string())) {
            if (!bh::isPowerClass(bh::classifyButton(button.name)))
                continue;
            bh::Matcher matcher(ix);
            matcher.start(bh::buttonTimings(button).timings);
            const auto& candidates = matcher.candidates();
            if (std::find(candidates.begin(), candidates.end(), i) != candidates.end()) {
                ++recovered[brand];
                break;
            }
        }
    }
    for (const auto& [brand, n] : indexed)
        std::cout << brand << ": " << n << " indexed, " << empty[brand] << " without decoded keys, "
                  << recovered[brand] << " retained by at least one of their own power frames\n";
}
} // namespace

int main(int argc, char** argv) {
    try {
        exercise();
        if (argc == 2)
            survey(argv[1]);
        else if (argc == 3 && std::string(argv[1]) == "--buttons")
            surveyButtons(argv[2]);
        else if (argc != 1)
            throw std::runtime_error("Usage: ir_picker_tests [FOLDER | --buttons INDEX.bin]");
        std::cout << "Picker checks passed\n";
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
