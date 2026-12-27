#include "ha_room.h"
#include "ha_fixture.h"
#include <home_assistant/ha_esp.h>
#include <home_assistant/ha_switches.h>
#include <freertos/FreeRTOS.h>
#include <freertos/task.h>
#include <atomic>
#include <cstdio>

namespace ota_trial::lan {
namespace {
// The display owns the adapters. A lighting call can run alongside one
// outlet request, each with its own connection and result.
class LinkedOutlets final : public sim::SwitchPort {
public:
    LinkedOutlets(sim::DemoDial& dial, ha_enrollment::SwitchAccount account)
        : dial(dial), account(std::move(account)), switches(this->account.entities, dial.defaults.timing) {}

    bool activateLighting(const std::string& role) override {
        if (switches.stopped() || !dial.devices.switchServiceOnline() || !lightingRole.empty())
            return false;
        lightingRole = role;
        if (xTaskCreate(activate, "ha_scene", 20480, this, 4, nullptr) == pdPASS)
            return true;
        lightingRole.clear();
        return false;
    }

    void startScene() override { switches.startScene(); }
    void lostLink() {
        switches.startScene();
        reconnect = true;
    }

    const av::Command& sample(av::State& seen, av::Millis now) override {
        const bool stopped = switches.stopped();
        auto& lights = dial.worker.goals.lights;
        if (lightingDone.exchange(false)) {
            using Result = sim::LightingButtons::Result;
            if (lightingStatus == ha::Outcome::stopSession)
                switches.stop();
            const auto outcome = lightingStatus == ha::Outcome::ok      ? Result::accepted
                                 : lightingStatus == ha::Outcome::retry ? Result::uncertain
                                                                        : Result::refused;
            lights.finish(outcome, now, dial.worker.output);
            lightingRole.clear();
        }
        if (busy && finished.load()) {
            busy = false;
            if (on)
                switches.recordWrite(reply.outcome);
            else if (switches.recordRead(reply, now) && !idle)
                log(now, "HA read " + label + " " + reply.value.state);
            if (!switches.stopped() && on && reply.outcome != ha::Outcome::ok)
                log(now, "HA write unconfirmed. Read the switch before retrying.");
        }
        if (!stopped && switches.stopped()) {
            log(now, "HA session stopped. Restart and check Home Assistant authorization.");
            std::puts("OTA linked stopped");
        }
        if (!dial.devices.switchServiceOnline() || switches.stopped())
            lights.linked.clear();
        else if (lights.linked.empty())
            for (const auto& item : account.lighting)
                lights.linked.insert(item.first);
        switches.sample(seen);
        return switches.inFlight();
    }

    const char* poll(const av::Decision& step, av::Millis now) override {
        if (busy || switches.stopped() || !dial.devices.switchServiceOnline())
            return nullptr;
        if (auto action = switches.beginWrite(step, now)) {
            if (send(action->entity, action->on, false, now))
                return "Home Assistant HTTPS (loopback)";
            return nullptr;
        }
        const bool observe = step.phase == av::Phase::ready;
        auto id = observe ? switches.refresh(now) : switches.nextRead(step, now);
        if (id)
            send(*id, {}, observe, now);
        return nullptr;
    }

private:
    sim::DemoDial& dial;
    const ha_enrollment::SwitchAccount account;
    ha::Switches switches;
    ha::SwitchClient client{account, ha_fixture::certificate()};
    std::string entity, label;
    std::optional<bool> on;
    ha::Reply reply{};
    bool busy = false, idle = false;
    std::atomic<bool> finished{false}, reconnect{false};

    void log(av::Millis now, const std::string& message) const { dial.worker.output.line(now, message); }

    bool send(const std::string& id, std::optional<bool> command, bool background, av::Millis now) {
        entity = id;
        on = command;
        idle = background;
        if (!on && !idle) {
            for (size_t i = 0; i < account.entities.size(); ++i)
                if (account.entities[i] == id)
                    label = dial.defaults.switches[i].label;
        }
        finished = false;
        busy = true;
        if (xTaskCreate(perform, "ha_request", 20480, this, 4, nullptr) == pdPASS)
            return true;
        reply = {ha::Outcome::retry};
        finished = true;
        log(now, "HA request worker unavailable");
        return false;
    }

    // Lighting owns a separate connection. It cannot occupy an outlet write
    // slot, deliver a switch observation or schedule a second POST.
    std::string lightingRole;
    std::atomic<bool> lightingDone{false};
    ha::Outcome lightingStatus{};
    static void activate(void* context) {
        auto& self = *static_cast<LinkedOutlets*>(context);
        {
            ha::SwitchClient scene(self.account, ha_fixture::certificate());
            self.lightingStatus = scene.activateScene(self.lightingRole);
        }
        self.lightingDone = true;
        vTaskDelete(nullptr);
    }

    static void perform(void* context) {
        auto& self = *static_cast<LinkedOutlets*>(context);
        if (self.reconnect.exchange(false))
            self.client.disconnect();
        self.reply = self.on ? self.client.write(self.entity, *self.on) : self.client.read(self.entity);
        self.finished = true;
        vTaskDelete(nullptr);
    }
};

std::optional<LinkedOutlets> linked;
} // namespace

bool linkedEvent(sim::DemoDial& dial, std::string_view line, puck::Millis now) {
    if (line == "tryha" && !linked) {
        if (!dial.worker.canReconfigure() || dial.devices.inFlight().device != av::Device::none ||
            !dial.devices.switchServiceOnline()) {
            dial.worker.output.line(now, "Finish the scene and reconnect before testing HA links.");
            std::puts("OTA linked available");
            return true;
        }
        try {
            auto account = ha_enrollment::switchAccount(dial.defaults);
            // The test firmware must never connect to a user-selected host.
            if (account && account->origin == ha_fixture::origin && ha_fixture::start(true)) {
                dial.worker.outlets = &linked.emplace(dial, std::move(*account));
                dial.worker.output.line(now, "Using saved HA links on loopback until restart.");
                std::puts("OTA linked active");
                return true;
            }
        } catch (const std::exception&) {
            // Never expose a private record in an error.
        }
        dial.worker.output.line(now, "Check the saved test account in Home Assistant setup.");
        std::puts("OTA linked stopped");
        return true;
    }
    if (!linked)
        return false;
    if (line == "dropha") {
        ha_fixture::loseReply();
        dial.worker.output.line(now, "The next HA command will take effect without a reply.");
    } else if (line == "lagha") {
        ha_fixture::delayState();
        dial.worker.output.line(now, "The next HA switch change will report its previous state once.");
    } else if (line == "denylight") {
        ha_fixture::rejectLighting();
        dial.worker.output.line(now, "Test server will reject the next lighting request.");
    } else if (line == "denyha") {
        ha_fixture::revoke();
        dial.worker.output.line(now, "Test server will reject the next request.");
    } else if (line == "outlets" || line == "n" || line == "rejoin") {
        linked->lostLink();
        return false; // The station fixture changes the service state.
    } else
        return line.starts_with("s "); // Local mock switch faults no longer apply.
    return true;
}
} // namespace ota_trial::lan
