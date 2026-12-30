// CXX generates both sides of the ABI. Keep all C++ storage and iterators
// here. Rust owns the picker, page history, examples and database surveys.
#pragma once
#include "rust/cxx.h"
#include "core/builder.hpp"
#include "core/matcher.hpp"
#include <algorithm>
#include <memory>
#include <stdexcept>

namespace picker {
using QuestionKind = bh::Question::Kind;
using StartResult = bh::Matcher::StartResult;
using Button = bh::Btn;
using Group = bh::Group;
inline rust::Vec<uint32_t> copy(const std::vector<uint32_t>& source) {
    rust::Vec<uint32_t> out;
    out.reserve(source.size());
    for (auto n : source)
        out.push_back(n);
    return out;
}
inline rust::String button_name(uint8_t key) {
    return bh::btnLabel(bh::Btn(key));
}
inline Button classify(rust::Str name) {
    return bh::classifyButton(std::string(name));
}
inline rust::Vec<uint32_t> nec(uint32_t address, uint32_t command) {
    return copy(bh::encode({bh::Proto::NEC, address, command}).timings);
}

struct Recording {
    std::vector<bh::IrButton> keys;
    size_t size() const { return keys.size(); }
    rust::String name(size_t n) const { return keys.at(n).name; }
    rust::Vec<uint32_t> timings(size_t n) const { return copy(bh::buttonTimings(keys.at(n)).timings); }
};
inline std::unique_ptr<Recording> load_recording(rust::Str file) {
    return std::make_unique<Recording>(Recording{bh::loadIrFile(std::string(file))});
}

class Engine {
    bh::Index index;
    bh::Matcher matcher{index};
    bh::Question question;
    bh::BuildReport report;

public:
    Engine() = default;
    Engine(const Engine&) = delete;
    bool load(rust::Str file) {
        std::string error;
        if (!index.load(std::string(file), error))
            throw std::runtime_error(error);
        return index.builderRev == bh::kBuilderRev;
    }
    void build(rust::Str root) {
        if (!bh::buildIndex(std::string(root), index, report))
            throw std::runtime_error(report.error);
    }
    bool save(rust::Str file) const { return index.save(std::string(file)); }
    size_t files() const { return report.files; }
    size_t decoded() const { return report.powerDecoded; }
    size_t raw() const { return report.powerRaw; }
    size_t missing() const { return report.skippedNoPower; }
    size_t universal() const { return report.skippedUniversal; }
    uint32_t add_string(rust::Str name) {
        index.strings.emplace_back(std::string(name));
        return uint32_t(index.strings.size() - 1);
    }
    void add_remote(Group group, uint32_t brand, uint32_t model, uint32_t set) {
        index.remotes.push_back({group, brand, model, 0, set});
        index.codesetCount = std::max(index.codesetCount, set + 1);
    }
    void add_key(uint32_t id, uint8_t key, uint32_t address, uint32_t cmd) {
        index.sigs.push_back({bh::canonicalKey({bh::Proto::NEC, address, cmd}), id, bh::Btn(key)});
    }
    void finish() {
        std::sort(index.sigs.begin(), index.sigs.end(), [](auto a, auto b) { return a.key < b.key; });
        index.buildDerived();
    }
    uint32_t size() const { return uint32_t(index.remotes.size()); }
    uint32_t brand(uint32_t id) const { return index.remotes.at(id).brand; }
    uint32_t set(uint32_t id) const { return index.remotes.at(id).codeset; }
    uint8_t group(uint32_t id) const { return uint8_t(index.remotes.at(id).group); }
    rust::String category(uint32_t id) const { return bh::groupLabel(index.remotes.at(id).group); }
    rust::String model(uint32_t id) const { return index.strings.at(index.remotes.at(id).model); }
    rust::String path(uint32_t id) const { return index.strings.at(index.remotes.at(id).path); }
    const std::string& label(uint32_t id) const { return index.strings.at(brand(id)); }
    bool raw_only(uint32_t id) const { return index.remoteStart.at(id) == index.remoteStart.at(id + 1); }
    rust::Vec<uint8_t> keys(uint32_t id) const {
        rust::Vec<uint8_t> out;
        for (auto n = index.remoteStart.at(id); n < index.remoteStart.at(id + 1); ++n)
            out.push_back(uint8_t(index.byRemote.at(n).btn));
        return out;
    }
    StartResult start(rust::Slice<const uint32_t> data) { return matcher.start({data.begin(), data.end()}); }
    void start_brand(uint32_t id) { matcher.startBrand(id); }
    QuestionKind next() {
        question = matcher.next();
        return question.kind;
    }
    uint8_t button() const { return uint8_t(question.btn); }
    size_t options() const { return question.options.size(); }
    rust::String option(size_t i) const { return question.options.at(i); }
    uint32_t value(size_t i) const { return question.values.at(i); }
    bool press(rust::Slice<const uint32_t> data, rust::String& note) {
        std::string message;
        bool ok = matcher.answerPress(question.btn, {data.begin(), data.end()}, message);
        note = rust::String(message);
        return ok;
    }
    void missing_key() { matcher.answerNoSuchButton(question.btn); }
    void choose_brand(uint32_t id) { matcher.answerBrand(id); }
    void choose_group(uint8_t id) { matcher.answerCategory(bh::Group(id)); }
    void other() { matcher.answerBrandOther(question.values); }
    void skip() { matcher.skip(question); }
    bool done() const { return matcher.done(); }
    bool fuzzy() const { return matcher.fuzzy(); }
    size_t set_count() const { return matcher.codesetCount(); }
    const std::vector<uint32_t>& candidates() const { return matcher.candidates(); }
    rust::Vec<uint32_t> ranked() const { return copy(matcher.rankedRemotes(matcher.codesetCount())); }
};
inline std::unique_ptr<Engine> create() {
    return std::make_unique<Engine>();
}
} // namespace picker
