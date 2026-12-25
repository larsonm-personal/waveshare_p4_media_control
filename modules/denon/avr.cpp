#include <denon/avr.h>
#include <tinyxml2.h>

namespace denon {

const Query identity{"/goform/Deviceinfo.xml", nullptr};

// The receiver replies in request order without echoing these names.
const Query mainZone{"/goform/AppCommand.xml",
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n"
    "<tx><cmd id=\"1\">GetAllZonePowerStatus</cmd>"
    "<cmd id=\"1\">GetAllZoneSource</cmd>"
    "<cmd id=\"1\">GetAllZoneVolume</cmd>"
    "<cmd id=\"1\">GetAllZoneMuteStatus</cmd>"
    "<cmd id=\"1\">GetSurroundModeStatus</cmd></tx>\r\n"};

const Query diagnostics{"/goform/AppCommand0300.xml",
    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n"
    "<tx><cmd id=\"3\"><name>GetAudioInfo</name><list>"
    "<param name=\"signal\"></param><param name=\"fs\"></param>"
    "</list></cmd><cmd id=\"3\"><name>GetVideoInfo</name><list>"
    "<param name=\"hdmisigin\"></param><param name=\"hdmisigout\"></param>"
    "</list></cmd><cmd id=\"3\"><name>GetSurroundParameter</name><list>"
    "<param name=\"dyncomp\"></param><param name=\"loudness\"></param>"
    "</list></cmd><cmd id=\"3\"><name>GetAudyssey</name><list>"
    "<param name=\"dynamicvol\"></param><param name=\"dynamiceq\"></param>"
    "</list></cmd></tx>\r\n"};

namespace {
using tinyxml2::XMLDocument;
using tinyxml2::XMLElement;

const XMLElement* rootOf(XMLDocument& doc, std::string_view xml, const char* root) {
    if (xml.empty() || xml.size() > 256 * 1024 || xml.find('\0') != xml.npos ||
        xml.find("<!DOCTYPE") != xml.npos ||
        doc.Parse(xml.data(), xml.size()) != tinyxml2::XML_SUCCESS) return nullptr;
    const auto* element = doc.RootElement();
    if (!element || element->NextSiblingElement() || std::string_view(element->Name()) != root)
        return nullptr;
    return element;
}

const XMLElement* child(const XMLElement* node, const char* name) {
    auto* item = node ? node->FirstChildElement(name) : nullptr;
    return item && !item->NextSiblingElement(name) ? item : nullptr;
}

std::string value(const XMLElement* node) {
    if (!node || node->FirstChildElement() || !node->GetText()) return {};
    std::string_view text = node->GetText();
    const auto start = text.find_first_not_of(" \r\n\t");
    if (start == text.npos) return {};
    text = text.substr(start, text.find_last_not_of(" \r\n\t") + 1 - start);
    if (text.size() > 160 || text.find_first_of("\r\n\t") != text.npos) return {};
    return std::string(text);
}

// Accept only the receiver's signed decimal format, independent of locale.
// Do not use dispvalue, which can be on a different scale.
std::optional<double> decibels(std::string_view s) {
    const bool negative = !s.empty() && s.front() == '-';
    if (negative || (!s.empty() && s.front() == '+')) s.remove_prefix(1);
    if (s.empty() || s.front() < '0' || s.front() > '9') return {};
    int whole = 0;
    while (!s.empty() && s.front() >= '0' && s.front() <= '9') {
        whole = whole * 10 + s.front() - '0';
        if (whole > 100) return {};
        s.remove_prefix(1);
    }
    if (!s.empty() && s != ".0" && s != ".5") return {};
    const double db = (negative ? -1 : 1) * (whole + (s == ".5" ? 0.5 : 0.0));
    if (db < -80 || db > 18) return {};
    return db;
}

std::string parameter(const XMLElement* list, std::string_view key) {
    for (auto* p = list ? list->FirstChildElement("param") : nullptr; p;
         p = p->NextSiblingElement("param")) {
        if (!p->Attribute("name") || key != p->Attribute("name")) continue;
        if (p->Attribute("control", "0")) return {};
        auto text = value(p);
        return text.find_first_not_of('-') == text.npos ? std::string{} : text;
    }
    return {};
}

// CmdNo values from the X3900H Deviceinfo.xml lists, in enum order.
template<class T>
std::optional<T> setting(const XMLElement* list, const char* key, char last) {
    const auto code = parameter(list, key);
    if (code.size() != 1 || code[0] < '0' || code[0] > last) return {};
    return static_cast<T>(code[0] - '0');
}
} // namespace

std::optional<std::string> parseModel(std::string_view xml) {
    XMLDocument doc;
    auto model = value(child(rootOf(doc, xml, "Device_Info"), "ModelName"));
    if (model.empty()) return {};
    return model;
}

std::optional<Zone> parseZone(std::string_view xml) {
    XMLDocument doc;
    auto* root = rootOf(doc, xml, "rx");
    const XMLElement* reply[5]{};
    auto* cmd = root ? root->FirstChildElement() : nullptr;
    for (auto& slot : reply) {
        if (!cmd || std::string_view(cmd->Name()) != "cmd") return {};
        slot = cmd;
        cmd = cmd->NextSiblingElement();
    }
    if (cmd) return {};
    Zone zone{};
    const auto power = value(child(reply[0], "zone1"));
    if (power == "ON") zone.power = Power::on;
    else if (power == "OFF" || power == "STANDBY") zone.power = Power::standby;
    else return {};
    zone.input = value(child(child(reply[1], "zone1"), "source"));
    zone.volumeDb = decibels(value(child(child(reply[2], "zone1"), "volume")));
    const auto mute = value(child(reply[3], "zone1"));
    if (mute == "on" || mute == "ON") zone.muted = true;
    if (mute == "off" || mute == "OFF") zone.muted = false;
    zone.listeningMode = value(child(reply[4], "surround"));
    return zone;
}

std::optional<Signal> parseSignal(std::string_view xml) {
    XMLDocument doc;
    auto* root = rootOf(doc, xml, "rx");
    if (!root) return {};
    Signal result;
    bool known = false;
    for (auto* cmd = root->FirstChildElement("cmd"); cmd; cmd = cmd->NextSiblingElement("cmd")) {
        auto name = value(child(cmd, "name"));
        auto* list = child(cmd, "list");
        if (!list) continue;
        if (name == "GetAudioInfo") {
            result.codec = parameter(list, "signal");
            result.sampleRate = parameter(list, "fs");
            known = true;
        } else if (name == "GetVideoInfo") {
            result.hdmiIn = parameter(list, "hdmisigin");
            result.hdmiOut = parameter(list, "hdmisigout");
            known = true;
        } else if (name == "GetSurroundParameter") {
            result.compression = setting<Compression>(list,"dyncomp",'4');
            result.loudness = setting<bool>(list,"loudness",'1');
            known = true;
        } else if (name == "GetAudyssey") {
            result.dynamicVolume = setting<DynamicVolume>(list,"dynamicvol",'3');
            result.dynamicEq = setting<bool>(list,"dynamiceq",'1');
            known = true;
        }
    }
    if (!known) return {};
    return result;
}
} // namespace denon
