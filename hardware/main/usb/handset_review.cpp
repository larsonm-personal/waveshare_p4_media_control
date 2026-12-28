#include "handsets.h"
#include "files.h"
#include "volume.h"
#include <image_remote.h>
#include <artwork.h>
#include <nlohmann/json.hpp>
#include <psa/crypto.h>
#include <sstream>

namespace maintenance::drive {
namespace {
using Json = nlohmann::json;
std::string checksum(const std::string& data) {
    uint8_t digest[32];
    size_t size{};
    if (psa_crypto_init() != PSA_SUCCESS ||
        psa_hash_compute(PSA_ALG_SHA_256, reinterpret_cast<const uint8_t*>(data.data()), data.size(), digest,
                         sizeof(digest), &size) != PSA_SUCCESS ||
        size != sizeof(digest))
        throw std::runtime_error("Cannot check drawing");
    constexpr char hex[] = "0123456789abcdef";
    std::string actual;
    actual.reserve(64);
    for (const auto byte : digest) {
        actual += hex[byte >> 4];
        actual += hex[byte & 15];
    }
    return actual;
}

std::string folder(wl_handle_t drive, const Json& choice) {
    // Room validation checks the ID before it becomes part of a path.
    return fatPath(drive, "remotes/") + choice.at("profile").get<std::string>() + "/";
}

const char* buildRecord(wl_handle_t drive, const std::string& role, const Json& choice, std::string& record) {
    const auto path = folder(drive, choice);
    std::string file;
    if (!readText(path + "profile.jsonc", file, remote_store::maxMap))
        return "Check profile.jsonc";
    std::string svg;
    if (!readText(path + "face.svg", svg, remote_store::maxSvg) || svg.empty())
        return "Check face.svg";
    return compileHandset(role, choice, std::move(file), std::move(svg), record);
}
} // namespace

const char* checkHandset(std::string profile, const std::string& svg, Json& document) {
    if (profile.size() > remote_store::maxMap || svg.empty() || svg.size() > remote_store::maxSvg)
        return "Check handset size";
    try {
        std::istringstream input(std::move(profile));
        document = image_remote::readDocument(input);
        if (document.at("image").at("sha256") != checksum(svg))
            return "Drawing mismatch";
    } catch (const std::exception&) {
        return "Check remote layout";
    }
    return nullptr;
}
void prepareHandsetArtwork(Json& document, std::string& svg, const Json& hideTags) {
    if (image_remote::prepareArtwork(document, svg, hideTags))
        document.at("image").at("sha256") = checksum(svg);
}

const char* compileHandset(const std::string& role, const Json& choice, std::string profile, std::string svg,
                           std::string& record) {
    Json document;
    if (const auto* error = checkHandset(std::move(profile), svg, document))
        return error;
    try {
        image_remote::bindSelection(document, role, choice);
    } catch (const std::exception&) {
        return "Check remote layout";
    }
    try {
        prepareHandsetArtwork(document, svg, choice.value("hide_tags", Json::array({"app_shortcut"})));
    } catch (const std::exception&) {
        return "Check SVG artwork";
    }
    for (auto& key : document.at("buttons"))
        key.erase("tags");
    record = remote_store::compressPair(document.dump(-1, ' ', true), svg);
    return nullptr;
}

// Compare on connect and eject. A pre-existing broken folder is unrelated to
// a display edit. A changed drawing or map is itself a settings proposal.
Fingerprints fingerprintHandsets(wl_handle_t drive, const Json& choices) {
    Fingerprints result;
    for (size_t i = 0; i < remote_store::roles.size(); ++i) {
        const auto role = remote_store::roles[i];
        if (!choices.contains(role))
            continue;
        const auto path = folder(drive, choices.at(role));
        std::string bytes;
        if (readText(path + "profile.jsonc", bytes, remote_store::maxMap))
            result[i] = checksum(bytes);
        result[i] += '/';
        if (readText(path + "face.svg", bytes, remote_store::maxSvg))
            result[i] += checksum(bytes);
    }
    return result;
}

const char* preparePack(wl_handle_t drive, int bank, const Json& saved, const Json& selected,
                        const Fingerprints& before, const Fingerprints& after, std::string& pack) {
    if (saved == selected && before == after)
        return nullptr;
    try {
        remote_store::Records records;
        for (size_t i = 0; i < records.size(); ++i) {
            const std::string role(remote_store::roles[i]);
            if (!selected.contains(role))
                continue;
            const auto& choice = selected.at(role);
            if (bank >= 0 && before[i] == after[i] && saved.contains(role) && saved.at(role) == choice) {
                records[i] = remote_store::record(role, bank);
                // Verify zlib length and checksum before carrying an old record forward.
                remote_store::inflateRecord(records[i]);
            } else if (const auto* error = buildRecord(drive, role, choice, records[i]))
                return error;
        }
        pack = remote_store::pack(records);
        if (pack.size() > remote_store::bankBytes)
            return "Remote pack too large";
        return nullptr;
    } catch (const std::exception&) {
        return "Cannot pack remotes";
    }
}
} // namespace maintenance::drive
