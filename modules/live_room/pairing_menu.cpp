#include "pairing_menu.h"
#include <nlohmann/json.hpp>
#include <utility>

namespace live_room {
using namespace puck;
using Json = nlohmann::json;
namespace {
struct Device {
    const char* id{};
    const char* title{};
    const char* instruction{};
    const char* confirm = nullptr;
    const char* waiting = nullptr;
};
constexpr Device devices[] = {
    {"denon", "Denon receiver", "Check the receiver model", "Verify and save", "Checking receiver..."},
    {"tv", "LG TV", "Approve on the TV", "Pair TV", "Approve on the TV"},
    {"shield", "NVIDIA Shield", "Enter the TV code in Webmin"},
    {"home_assistant", "Home Assistant", "Link devices in Webmin"},
};

void startList(Face& face, const char* title, const char* back) {
    const auto previous = face.view == View::pairing ? face.choices.previous : face.list;
    face.view = View::pairing;
    ++face.listRevision;
    auto& list = face.choices;
    list = {};
    list.previous = previous;
    list.title = title;
    list.back = back;
    face.list = {};
}

void row(Face& face, std::string label, std::string note = {}, std::string id = {}) {
    face.choices.rows.push_back({std::move(label), std::move(note), true, false, std::move(id)});
    ++face.list.count;
}
} // namespace

void PairingMenu::open(Face& face) {
    step = Step::devices;
    startList(face, "Pair equipment", "Settings");
    for (const auto& item : devices)
        row(face, item.title, item.instruction, item.id);
}

void PairingMenu::close(Face& face, Json& output) const {
    if (face.view != View::pairing)
        return;
    if (step != Step::devices)
        output["pair"] = {{"op", "cancel"}};
    face.view = View::settings;
    face.list = face.choices.previous;
    face.choices = {};
}

void PairingMenu::press(Face& face, Key key, Json& output) {
    if (key == Key::pairEquipment) {
        open(face);
        return;
    }
    if (key == Key::back || key == Key::closeMenu) {
        if (step == Step::devices || key == Key::closeMenu)
            close(face, output);
        else {
            output["pair"] = {{"op", "cancel"}};
            open(face);
        }
        return;
    }
    const auto index = face.selectedRow(key);
    if (index < 0)
        return;
    if (step == Step::devices)
        device = index;
    const auto& target = devices[device];
    auto request = [&](const char* op) { output["pair"] = {{"op", op}, {"device", target.id}}; };
    auto page = [&](Step next, const char* back) {
        step = next;
        startList(face, target.title, back);
    };

    if (step == Step::devices) {
        if (!target.confirm) {
            request("form");
            return;
        }
        request("find");
        page(Step::searching, "Cancel");
        row(face, "Searching Wi-Fi...");
    } else if (step == Step::results) {
        if (index == face.list.count - 1) {
            request("form");
            return;
        }
        auto match = std::move(face.choices.rows[index]);
        selection = match.id;
        page(Step::review, "Cancel");
        row(face, std::move(match.title), std::move(match.note), selection);
        row(face, target.confirm, target.instruction);
    } else if (step == Step::review && index == 1) {
        request("connect");
        output["pair"]["id"] = selection;
        page(Step::connecting, "Cancel");
        row(face, target.waiting);
    } else if (step == Step::finished && index == 1) {
        request("form");
    }
}

void PairingMenu::update(Face& face, const Json& reply) {
    if (face.view != View::pairing)
        return;
    startList(face, devices[device].title, "Devices");
    if (reply.contains("matches")) {
        step = Step::results;
        for (const auto& item : reply.at("matches"))
            row(face, item.at("label").get<std::string>(), item.at("note").get<std::string>(),
                item.at("id").get<std::string>());
        if (!face.list.count)
            face.choices.title = "No devices found";
    } else {
        step = Step::finished;
        if (reply.value("saved", false)) {
            row(face, "Connection saved");
            return;
        }
        row(face, reply.at("error").get<std::string>());
    }
    row(face, "Open device form", "Enter an address in Webmin");
}
} // namespace live_room
