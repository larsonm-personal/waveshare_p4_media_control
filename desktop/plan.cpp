#include "room.h"
#include <fstream>
#include <iomanip>
#include <iostream>
#include <stdexcept>
#include <nlohmann/json.hpp>

namespace {
using namespace sim;
using Plug = MockEquipment::PlugTest;
using av::Phase;

const char* usage =
    "puck_plan [--config FILE] [--plug-b normal|slow|lost|stuck] [START GOAL ...]\n"
    "Choose off, disc, shield, roku or phone. The default is off shield off.\n"
    "The first scene sets the starting state. Plug B faults begin with the first change.\n"
    "Offline simulation only. Reads config.example.json unless given a file.\n";

const char* power(av::Power value) {
    return value == av::Power::on ? "on" : value == av::Power::off ? "off" : "unknown";
}

// Keep personal route names out of shareable traces.
std::string route(const std::string& input) {
    if (input.empty()) return "unknown";
    if (auto source = denon::inputFromName(input)) return denon::name(*source);
    return "custom input";
}

std::string observed(const av::State& state, Millis now) {
    const auto avr = state.receiver.at(now);
    std::string line = std::string("Denon ") + power(avr);
    if (avr == av::Power::on) line += " (" + route(state.input.at(now)) + ")";
    return line + "   TV " + power(state.tv.at(now)) +
           "   Plug A " + power(state.subA.at(now)) + "   Plug B " + power(state.subB.at(now));
}

std::string request(const av::Command& cmd, const SceneTarget& target) {
    const auto label = deviceName(cmd) + " ";
    if (cmd.device == av::Device::input) return label + route(cmd.input);
    if (cmd.device != av::Device::audio) return label + power(cmd.power);
    for (const auto& setting : target.audio) {
        if (setting.label != cmd.setting) continue;
        const auto& value = setting.value;
        if (auto v = std::get_if<denon::SoundMode>(&value)) return label + denon::name(*v);
        if (auto v = std::get_if<denon::Compression>(&value)) return label + denon::name(*v);
        if (auto v = std::get_if<denon::DynamicVolume>(&value)) return label + denon::name(*v);
        if (auto v = std::get_if<denon::SetDynamicEq>(&value)) return label + (v->enabled ? "on" : "off");
        if (auto v = std::get_if<denon::SetLoudness>(&value)) return label + (v->enabled ? "on" : "off");
    }
    return cmd.setting;
}

std::ostream& line(Millis now, const char* label) {
    return std::cout << std::right << std::setw(7) << now << " ms   " << std::left << std::setw(10) << label;
}

bool rehearse(const Config& cfg, const std::vector<Scene>& scenes, Plug test) {
    Room room(cfg);
    Millis now = 0;
    std::cout << "Offline simulation   |   125 ms ticks   |   " << cfg.timing.timeout
              << " ms per attempt   |   " << cfg.timing.maxAttempts << " max attempts per step\n";
    for (size_t i = 0; i < scenes.size(); ++i) {
        const auto scene = scenes[i];
        const auto& target = cfg.forScene(scene);
        std::cout << '\n';
        line(now, i == 0 ? "Start" : "Select") << name(scene) << '\n';
        // Room has already sampled the starting scene at time zero.
        if (i > 0) {
            if (i == 1) room.setPlugTest(test);
            room.select(scene, now);
            room.update(now);
        }
        Phase previous = Phase::ready;
        unsigned attempt = 0;
        std::string last;
        for (;;) {
            const auto& step = room.decision();
            const auto state = observed(room.seen(), now);
            const auto device = deviceName(step.command);
            if (step.phase == Phase::failed) {
                line(now, "Stopped") << device << " timed out\n";
                line(now, "State") << state << '\n';
                return false;
            }
            if (step.phase == Phase::ready) {
                for (const auto& setting : target.audio) {
                    if (!denon::matches(room.receiver(), setting.value).has_value())
                        line(now, "Skipped") << setting.label << " unavailable\n";
                }
                line(now, "Ready") << state << '\n';
                break;
            }
            if (state != last) line(now, "State") << state << '\n';
            if (step.phase == Phase::send) {
                line(now, "Request") << request(step.command, target) << "  [" << step.attempt
                                     << "/" << cfg.timing.maxAttempts << "]\n";
            } else if (step.phase != previous || step.attempt != attempt) {
                if (step.phase == Phase::missing)
                    line(now, "Wait") << device << " reading missing  [" << step.attempt
                                      << "/" << cfg.timing.maxAttempts << "]\n";
                if (step.phase == Phase::confirming)
                    line(now, "Wait") << "Confirm " << device << '\n';
                if (step.phase == Phase::lead)
                    line(now, "Wait") << step.remaining << " ms after both plugs report off, then check both again\n";
                if (step.phase == Phase::settling)
                    line(now, "Wait") << step.remaining << " ms for receiver to settle before plug power\n";
            }
            last = state;
            previous = step.phase;
            attempt = step.attempt;
            now += 125;
            room.update(now);
        }
        now += 125;
    }
    return true;
}
} // namespace

int main(int argc, char** argv) {
    try {
        std::string path = "config.example.json";
        Plug test = Plug::normal;
        std::vector<Scene> scenes;
        for (int i = 1; i < argc; ++i) {
            const std::string arg = argv[i];
            if (arg == "--help") {
                std::cout << usage;
                return 0;
            } else if (arg == "--config" && i+1 < argc) {
                path = argv[++i];
            } else if (arg == "--plug-b" && i+1 < argc) {
                const std::string mode = argv[++i];
                if (mode == "slow") test = Plug::slow;
                else if (mode == "lost") test = Plug::offline;
                else if (mode == "stuck") test = Plug::stuck;
                else if (mode == "normal") test = Plug::normal;
                else throw std::invalid_argument(usage);
            } else if (auto scene = sceneFromKey(arg)) {
                scenes.push_back(*scene);
            } else {
                throw std::invalid_argument(usage);
            }
        }
        if (scenes.empty()) scenes = {Scene::off, Scene::shield, Scene::off};
        if (scenes.size() < 2) throw std::invalid_argument(usage);
        std::ifstream file(path);
        if (!file) throw std::runtime_error("Cannot open scene configuration. Use --config FILE.");
        auto cfg = parseConfig(Json::parse(file));
        cfg.initial = scenes.front();
        return rehearse(cfg, scenes, test) ? 0 : 1;
    } catch (const nlohmann::json::exception&) {
        std::cerr << "Invalid or incomplete scene configuration.\n";
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
    }
    return 2;
}
