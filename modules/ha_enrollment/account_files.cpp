#include "account_files.h"
#include <switch_config.h>
#include <nlohmann/json.hpp>
#include <sstream>

namespace ha_enrollment {
namespace {
using Json = nlohmann::json;
extern const char form[] asm("_binary_home_assistant_token_entry_template_json_start");

Json parse(const std::string& text, bool comments) {
    std::istringstream input(text);
    return switch_plan::readDocument(input, comments);
}
} // namespace

std::string tokenTemplate() {
    return form;
}
const char* resetToken(const char* path, device_secret::Entry* edit) {
    return device_secret::resetEntry(path, form, maxEntry, edit);
}

std::string render(const Roles& roles, bool blank) {
    return renderDocument(configuration(roles, blank), blank);
}

// Both USB files are one account edit. The authenticated state list and the
// final assignment checks come from exactly the same code as Webmin.
const char* Enrollment::stageFiles(const Roles& roles, const std::string& file, const std::string& entry,
                                   std::string& proposal) {
    discard();
    device_secret::Entry credential;
    if (!entry.empty()) {
        try {
            auto doc = parse(entry, false);
            if (!doc.is_object() || doc.size() != 2 || doc.at("version") != 1 || !doc.at("token").is_string())
                return "Invalid token file";
            credential.text.swap(doc.at("token").get_ref<std::string&>());
        } catch (const std::exception&) {
            return "Invalid token file";
        }
    }

    try {
        auto doc = parse(file, true);
        if (!doc.is_object() || !doc.at("origin").is_string())
            return "Invalid HA settings";
        const auto current = configuration(roles);
        if (credential.text.empty() && doc == current)
            return nullptr;
        auto address = doc.at("origin").get<std::string>();
        doc.erase("origin");
        const bool allowHttp = doc.value("allow_http", false);
        doc.erase("allow_http");
        checkAssignments(roles, doc);
        if (address.empty()) {
            if (!doc.at("switches").empty() ||
                (doc.contains("lighting_scenes") && !doc.at("lighting_scenes").empty()) ||
                !credential.text.empty())
                return "Enter HA server";
            if (current.at("origin") != "")
                proposal = "null"; // Local Forget still required.
            return nullptr;
        }

        const char* error = nullptr;
        if (!connect(address, credential.text, allowHttp, error))
            return error ? error : "Check HA server and token";
        if (!select(roles, doc, proposal))
            return "Check HA assignments";
        return nullptr;
    } catch (const std::exception&) {
        return "Invalid HA settings";
    }
}
} // namespace ha_enrollment
