#pragma once
#include "private_store.h"
#include "media.h"
#include "storage/wheel_store.h"
#include <cstdint>
#include <optional>

namespace live_room {
class Settings {
public:
    Media media;
    PrivateStore saved;
    Json wheel;
    std::string revision;
    // Private monotone base for pending equipment changes, including wheel edits.
    uint64_t generation = 1;
    std::string warning;
    bool open();
    using Edit = wheel_files::Edit;
    // Takes public copies only. The owner must recheck the base before saving.
    static Edit validate(const Json& base, Json edited);
    void install(Edit edit, const Files& replacements = {});
    void apply(Json edited, const Files& replacements = {});
    Json remoteMenu() const;
    bool editRemotes(const Json& form);
    void restore();
    void recollect();
    void remember(const std::string& role, const Json& view);
    void flush();
    Json handsets() const;
    Json drawings() const;
    const Json& positions() const { return views; }
    trial::WheelStore& store() { return storage; }
    const auto& roles() const { return storage.assignments(); }
    void changed();
    void assistantFiles(bool replace);

private:
    trial::WheelStore storage;
    Json views = Json::object(), history = Json::object();
    bool dirty = false;
    void publish(const Files& files);
    void select(Json candidate, bool review, const Files& replacements = {});
    void stock(bool reset);
    std::string prepare(const Json& selected, const Files& replacements) const;
};
} // namespace live_room
