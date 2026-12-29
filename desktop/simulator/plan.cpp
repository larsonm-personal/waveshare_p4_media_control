#include <mock_equipment.h>
#include <scenes/scene_run.h>
#include <scene_config.h>
#include <scenes/scene_preview.h>
#include <wheel_files.h>
#include <fstream>
#include "config/config_store.h"
#include <iterator>
#include <algorithm>
#include <charconv>
#include <iomanip>
#include <iostream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
using namespace sim;
using Plug = MockEquipment::PlugTest;
using av::Phase;

struct SwitchTest {
    std::string id;
    Plug fault = Plug::normal;
    av::Power initial = av::Power::unknown;
    size_t slot = 0;

    void resolve(const Config& cfg) {
        if (id.empty())
            return;
        const auto it =
            std::find_if(cfg.switches.begin(), cfg.switches.end(), [&](const auto& s) { return s.id == id; });
        if (it == cfg.switches.end())
            throw std::invalid_argument("Unknown switch ID. Choose a switch from this room.");
        slot = static_cast<size_t>(it - cfg.switches.begin());
    }

    void apply(MockEquipment& devices) const {
        if (id.empty())
            return;
        if (initial != av::Power::unknown)
            devices.setSwitch(slot, initial);
        else
            devices.setPlugTest(fault, slot);
    }
};

const char* usage =
    "puck_plan [--goals] [--config FILE|DIR] [--tv-link standby|both] [--switch ID "
    "on|off|normal|slow|lost|stale|stuck] "
    "[--interrupt-ms N] [START GOAL ...]\n"
    "Choose off or a configured scene ID. The default is off, the initial scene, then off.\n"
    "--goals compares each goal with the same simulated start without sending commands.\n"
    "With no scene IDs it compares all scenes with the startup state. DIR reads the wheel files, including "
    "pages/.\n"
    "The first scene sets the starting state. --plug-b MODE is shorthand for --switch sub_b MODE.\n"
    "With --tv-link the Denon follows TV standby only, or both TV power commands.\n"
    "With --interrupt-ms N, replace an unfinished first goal after N ms with the next goal.\n"
    "Offline simulation only. Uses built-in factory settings unless given a file.\n";

const char* power(av::Power value) {
    return value == av::Power::on ? "on" : value == av::Power::off ? "off" : "unknown";
}

std::string observed(const av::State& state, const Switches& switches, Millis now) {
    const auto avr = state.receiver.at(now);
    std::string line = std::string("Denon ") + power(avr);
    if (avr == av::Power::on)
        line += " (" + publicRoute(state.input.at(now)) + ")";
    line += std::string("   TV ") + power(state.tv.at(now));
    for (size_t i = 0; i < switches.size(); ++i)
        line += "   " + switches[i].label + " " + power(state.outlet(i).at(now));
    return line;
}

std::ostream& line(Millis now, const char* label) {
    return std::cout << std::right << std::setw(7) << now << " ms   " << std::left << std::setw(10) << label;
}

Json planSettings(const std::filesystem::path& path) {
    if (path.empty())
        return factorySettings();
    if (!std::filesystem::is_directory(path))
        return readSettings(path);
    wheel_files::Files files;
    const bool jsonc = std::filesystem::exists(path / "room.jsonc");
    for (size_t i = 0; i < files.size(); ++i) {
        const auto& pair = wheel_files::pairs[i];
        const auto name = jsonc ? std::string(pair.live) : pair.source();
        std::ifstream file(path / name);
        if (!file)
            throw std::runtime_error("Cannot open " + name);
        files[i].assign(std::istreambuf_iterator<char>(file), {});
    }
    return wheel_files::read(files);
}

void compare(const Config& cfg, const std::vector<size_t>& scenes, const SwitchTest& test) {
    MockEquipment devices(cfg);
    test.apply(devices);
    av::State seen;
    devices.read(seen, 0);
    std::cout << "Offline preview from " << cfg.targets[cfg.initial].id << ". No commands. "
              << cfg.timing.maxAttempts << " attempts available per step.\n";
    const auto show = [&](const SceneTarget& target) {
        std::cout << "\n" << target.label << " [" << target.id << "]\n";
        for (const auto& goal : previewScene(cfg, target, seen, devices.receiver(), 0)) {
            const auto status = !goal.matches ? "unknown" : *goal.matches ? "match" : "different";
            std::cout << "  " << goal.phase << "  " << goal.property << "  expected " << goal.expected
                      << "  observed " << goal.observed << "  [" << status << "]";
            if (!goal.note.empty())
                std::cout << "  " << goal.note;
            std::cout << '\n';
        }
    };
    if (scenes.empty()) {
        for (const auto& target : cfg.targets)
            show(target);
    } else {
        for (size_t i = 1; i < scenes.size(); ++i)
            show(cfg.targets[scenes[i]]);
    }
}

bool rehearse(const Config& cfg, const std::vector<size_t>& scenes, const SwitchTest& test,
              Millis interruptMs, TvLink link) {
    // A private document session drives this synthetic transport. Running
    // the headless planner must not construct a dial, browser or renderer.
    SceneRun run(cfg, {}, link != TvLink::independent);
    MockEquipment devices(cfg, link);
    run.tick(devices, 0);
    Millis now = 0;
    std::cout << "Offline simulation   |   125 ms ticks   |   " << cfg.timing.timeout
              << " ms per attempt   |   " << cfg.timing.maxAttempts << " max attempts per step\n";
    if (link != TvLink::independent)
        std::cout << "Simulated HDMI-CEC   |   " << tvLinkDescription(link) << '\n';
    for (size_t i = 0; i < scenes.size(); ++i) {
        const auto scene = scenes[i];
        const auto& target = cfg.targets[scene];
        std::cout << '\n';
        line(now, i == 0 ? "Start" : "Select") << target.label << '\n';
        // The worker has already sampled the starting scene at time zero.
        if (i > 0) {
            if (i == 1)
                test.apply(devices);
            run.select(target, now);
            run.tick(devices, now);
        }
        const Millis interruptAt = i == 1 && interruptMs ? now + interruptMs : 0;
        Phase previous = Phase::ready;
        unsigned attempt = 0;
        std::string last;
        bool reported = false;
        for (;;) {
            const auto& resolved = i == 0 ? target : run.target();
            if (!reported && !run.ruleResult().empty()) {
                line(now, "Rule") << run.ruleResult() << '\n';
                reported = true;
            }
            const auto& step = run.status();
            const auto state = observed(run.seen(), cfg.switches, now);
            const auto device = deviceName(step.command, cfg.switches);
            if (devices.tvChangedReceiver())
                line(now, "Effect") << "Denon " << power(run.seen().receiver.at(now))
                                    << " with TV power change\n";
            if (step.phase == Phase::failed) {
                line(now, "Stopped") << device << " timed out\n";
                line(now, "State") << state << '\n';
                return false;
            }
            if (step.phase == Phase::ready) {
                for (const auto& setting : resolved.audio) {
                    if (!denon::matches(devices.receiver(), setting.value).has_value())
                        line(now, "Skipped") << setting.label << " unavailable\n";
                }
                line(now, "Ready") << state << '\n';
                now += 125;
                break;
            }
            if (state != last)
                line(now, "State") << state << '\n';
            if (step.phase == Phase::send) {
                line(now, "Request") << request(step.command, resolved, cfg.switches) << "  [" << step.attempt
                                     << "/" << cfg.timing.maxAttempts << "]\n";
            } else if (step.phase != previous || step.attempt != attempt) {
                if (step.phase == Phase::skipped)
                    line(now, "Skipped") << device << " optional switch timed out\n";
                if (step.phase == Phase::finishing)
                    line(now, "Wait") << "Earlier " << device << " request still in flight  [up to "
                                      << step.remaining << " ms]\n";
                if (step.phase == Phase::missing && step.command.device == av::Device::tvInput) {
                    line(now, "Wait") << tvIssue(run.seen().activeTvSource(now)) << ". Waiting for "
                                      << resolved.equipment.tvInput << "  [" << step.attempt << "/"
                                      << cfg.timing.maxAttempts << "]\n";
                } else if (step.phase == Phase::missing && step.remaining) {
                    line(now, "Wait") << device << " reading  [up to " << step.remaining << " ms]\n";
                } else if (step.phase == Phase::missing) {
                    const bool stale = staleSwitch(step, run.seen(), now);
                    line(now, "Wait") << device << (stale ? " reading stale  [" : " reading missing  [")
                                      << step.attempt << "/" << cfg.timing.maxAttempts << "]\n";
                }
                if (step.phase == Phase::confirming)
                    line(now, "Wait") << "Confirm " << device << '\n';
                if (step.phase == Phase::lead)
                    line(now, "Wait")
                        << step.remaining << " ms after protected switches report off, then recheck\n";
                if (step.phase == Phase::settling)
                    line(now, "Wait")
                        << step.remaining << " ms for receiver to settle before " << device << " on\n";
            }
            // Select the replacement before polling the old goal at this instant.
            if (interruptAt && now + 125 >= interruptAt) {
                now = interruptAt;
                line(now, "Interrupt") << target.label << '\n';
                break;
            }
            last = state;
            previous = step.phase;
            attempt = step.attempt;
            now += 125;
            run.tick(devices, now);
        }
    }
    return true;
}
} // namespace

int main(int argc, char** argv) {
    try {
        std::string path;
        SwitchTest test;
        TvLink link = TvLink::independent;
        unsigned interruptMs = 0;
        bool goals = false;
        std::vector<std::string> ids;
        for (int i = 1; i < argc; ++i) {
            const std::string arg = argv[i];
            if (arg == "--help") {
                std::cout << usage;
                return 0;
            } else if (arg == "--goals") {
                goals = true;
            } else if (arg == "--config" && i + 1 < argc) {
                path = argv[++i];
            } else if (arg == "--tv-link" && i + 1 < argc) {
                link = parseTvLink(argv[++i]);
            } else if (arg == "--interrupt-ms" && i + 1 < argc) {
                const std::string value = argv[++i];
                const auto end = value.data() + value.size();
                const auto parsed = std::from_chars(value.data(), end, interruptMs);
                if (parsed.ec != std::errc{} || parsed.ptr != end || !interruptMs)
                    throw std::invalid_argument("Expected a positive whole number of milliseconds.");
            } else if ((arg == "--plug-b" && i + 1 < argc) || (arg == "--switch" && i + 2 < argc)) {
                if (!test.id.empty())
                    throw std::invalid_argument("Choose one switch per rehearsal.");
                test.id = arg == "--plug-b" ? "sub_b" : argv[++i];
                if (test.id.empty())
                    throw std::invalid_argument("Expected a switch ID.");
                const std::string mode = argv[++i];
                if (auto fault = parseTest(mode))
                    test.fault = *fault;
                else if (mode == "on")
                    test.initial = av::Power::on;
                else if (mode == "off")
                    test.initial = av::Power::off;
                else
                    throw std::invalid_argument(usage);
            } else if (!arg.empty() && arg.front() != '-') {
                ids.push_back(arg);
            } else {
                throw std::invalid_argument(usage);
            }
        }
        if (interruptMs && ids.size() < 3)
            throw std::invalid_argument("Use --interrupt-ms N with a start, a goal and a replacement scene.");
        if (ids.size() == 1)
            throw std::invalid_argument(usage);
        auto cfg = parseWheel(planSettings(path));
        test.resolve(cfg);
        std::vector<size_t> scenes;
        std::transform(ids.begin(), ids.end(), std::back_inserter(scenes),
                       [&cfg](const auto& id) { return cfg.sceneIndex(id); });
        if (goals) {
            if (interruptMs)
                throw std::invalid_argument("Cannot interrupt a read-only preview.");
            cfg.timing.linkedTv = link != TvLink::independent;
            if (!scenes.empty())
                cfg.initial = scenes.front();
            compare(cfg, scenes, test);
            return 0;
        }
        if (scenes.empty())
            scenes = {0, cfg.initial ? cfg.initial : 1, 0};
        cfg.initial = scenes.front();
        return rehearse(cfg, scenes, test, interruptMs, link) ? 0 : 1;
    } catch (const nlohmann::json::exception&) {
        std::cerr << "Invalid or incomplete scene configuration.\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
    }
    return 2;
}
