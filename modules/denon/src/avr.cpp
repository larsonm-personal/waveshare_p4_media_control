#include <denon/avr.h>
#include <tinyxml2.h>
#include <algorithm>
#include <charconv>

namespace denon {

const Query identity{"/goform/Deviceinfo.xml", nullptr};

// The receiver replies in request order without echoing these names.
const Query mainZone{"/goform/AppCommand.xml", "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n"
                                               "<tx><cmd id=\"1\">GetAllZonePowerStatus</cmd>"
                                               "<cmd id=\"1\">GetAllZoneSource</cmd>"
                                               "<cmd id=\"1\">GetAllZoneVolume</cmd>"
                                               "<cmd id=\"1\">GetAllZoneMuteStatus</cmd>"
                                               "<cmd id=\"1\">GetSurroundModeStatus</cmd></tx>\r\n"};

const Query inputSettings{"/goform/AppCommand.xml", "<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n"
                                                    "<tx><cmd id=\"1\">GetRenameSource</cmd>"
                                                    "<cmd id=\"1\">GetDeletedSource</cmd></tx>\r\n"};

const Query sourceNames{"/ajax/inputs/get_config?type=3", nullptr};
const Query inputAssign{"/ajax/inputs/get_config?type=2", nullptr};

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
                        "</list></cmd><cmd id=\"3\"><name>GetInputSignal</name><list>"
                        "<param name=\"inputsigall\"></param></list></cmd></tx>\r\n"};

namespace {
using tinyxml2::XMLDocument;
using tinyxml2::XMLElement;

const XMLElement* rootOf(XMLDocument& doc, std::string_view xml, const char* root) {
    if (xml.empty() || xml.size() > maxReplyBytes || xml.find('\0') != xml.npos ||
        xml.find("<!DOCTYPE") != xml.npos || doc.Parse(xml.data(), xml.size()) != tinyxml2::XML_SUCCESS)
        return nullptr;
    const auto* element = doc.RootElement();
    if (!element || element->NextSiblingElement() || std::string_view(element->Name()) != root)
        return nullptr;
    return element;
}

const XMLElement* child(const XMLElement* node, const char* tag) {
    auto* item = node ? node->FirstChildElement(tag) : nullptr;
    return item && !item->NextSiblingElement(tag) ? item : nullptr;
}

std::string value(const XMLElement* node) {
    if (!node || node->FirstChildElement() || !node->GetText())
        return {};
    std::string_view text = node->GetText();
    const auto start = text.find_first_not_of(" \r\n\t");
    if (start == text.npos)
        return {};
    text = text.substr(start, text.find_last_not_of(" \r\n\t") + 1 - start);
    if (text.size() > 160 || text.find_first_of("\r\n\t") != text.npos)
        return {};
    return std::string(text);
}

// Accept only the receiver's signed decimal format, independent of locale.
// Do not use dispvalue, which can be on a different scale.
std::optional<double> decibels(std::string_view s) {
    const bool negative = !s.empty() && s.front() == '-';
    if (negative || (!s.empty() && s.front() == '+'))
        s.remove_prefix(1);
    if (s.empty() || s.front() < '0' || s.front() > '9')
        return {};
    int whole = 0;
    while (!s.empty() && s.front() >= '0' && s.front() <= '9') {
        whole = whole * 10 + s.front() - '0';
        if (whole > 100)
            return {};
        s.remove_prefix(1);
    }
    if (!s.empty() && s != ".0" && s != ".5")
        return {};
    const double db = (negative ? -1 : 1) * (whole + (s == ".5" ? 0.5 : 0.0));
    if (db < -80 || db > 18)
        return {};
    return db;
}

std::string parameter(const XMLElement* list, std::string_view key) {
    for (auto* p = list ? list->FirstChildElement("param") : nullptr; p; p = p->NextSiblingElement("param")) {
        if (!p->Attribute("name") || key != p->Attribute("name"))
            continue;
        if (p->Attribute("control", "0"))
            return {};
        auto text = value(p);
        return text.find_first_not_of('-') == text.npos ? std::string{} : text;
    }
    return {};
}

// GetInputSignal returns a matrix. Only control=2 marks an active position.
// A similarly shaped GetActiveSpeaker reply describes outputs.
std::vector<std::string> inputChannels(const XMLElement* list) {
    std::vector<std::string> channels;
    for (auto* p = list->FirstChildElement("param"); p; p = p->NextSiblingElement("param")) {
        if (!p->Attribute("control", "2") || !p->Attribute("name"))
            continue;
        const std::string_view key = p->Attribute("name");
        if (key.size() != 10 || key.substr(0, 8) != "inputsig" || key[8] < 'a' || key[8] > 'e' ||
            key[9] < '1' || key[9] > '4')
            continue;
        auto label = value(p);
        if (label.empty() || label.size() > 5 ||
            label.find_first_not_of("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789") != label.npos)
            return {}; // A partial set could be mistaken for a different layout.
        if (std::find(channels.begin(), channels.end(), label) == channels.end())
            channels.push_back(label);
    }
    return channels;
}

// Keep input and output independent. Only split an explicit range label
// from a signal description. Resolution alone says nothing about HDR.
void splitRange(std::string& signal, std::string& range) {
    range.clear();
    const std::string_view text = signal;
    for (const std::string_view tag : {"Dolby Vision", "HDR10+", "HDR10", "HLG", "HDR", "SDR"}) {
        if (text.size() < tag.size())
            continue;
        const auto start = text.size() - tag.size();
        if (text.substr(start) != tag || (start && text[start - 1] != ' ' && text[start - 1] != ':'))
            continue;
        range = tag;
        signal.resize(text.substr(0, start).find_last_not_of(" :/") + 1);
        return;
    }
}

// CmdNo values from the X3900H Deviceinfo.xml lists, in enum order.
template <class T> std::optional<T> setting(const XMLElement* list, const char* key, char last) {
    const auto code = parameter(list, key);
    if (code.size() != 1 || code[0] < '0' || code[0] > last)
        return {};
    return static_cast<T>(code[0] - '0');
}
} // namespace

std::optional<std::string> parseModel(std::string_view xml) {
    XMLDocument doc;
    auto model = value(child(rootOf(doc, xml, "Device_Info"), "ModelName"));
    if (model.empty())
        return {};
    return model;
}

InputList parseInputs(std::string_view device, std::string_view settings) {
    XMLDocument doc;
    auto* root = rootOf(doc, device, "Device_Info");
    if (!root)
        return {};
    InputList inputs;
    // Deviceinfo numbers the main zone 0. AppCommand uses zone1 for live state.
    for (auto* zone = root->FirstChildElement("DeviceZoneCapabilities"); zone;
         zone = zone->NextSiblingElement("DeviceZoneCapabilities")) {
        if (value(child(child(zone, "Zone"), "No")) != "0")
            continue;
        auto* list = child(child(zone, "InputSource"), "List");
        if (!list)
            return {};
        for (auto* item = list->FirstChildElement("Source"); item;
             item = item->NextSiblingElement("Source")) {
            const auto source = value(child(item, "FuncName"));
            if (!source.empty())
                inputs.push_back({source, {}, {}, value(child(item, "DefaultName"))});
        }
        break;
    }
    // Join by function name, never by row position or the renamed label.
    auto* reply = rootOf(doc, settings, "rx");
    if (!reply || inputs.empty())
        return {};
    for (auto* cmd = reply->FirstChildElement("cmd"); cmd; cmd = cmd->NextSiblingElement("cmd")) {
        auto* names = child(cmd, "functionrename");
        auto* list = names ? names : child(cmd, "functiondelete");
        if (!list)
            continue;
        for (auto* row = list->FirstChildElement("list"); row; row = row->NextSiblingElement("list")) {
            const auto source = value(child(row, "name"));
            auto found = std::find_if(inputs.begin(), inputs.end(),
                                      [&](const auto& input) { return input.source == source; });
            if (found == inputs.end())
                continue;
            if (names)
                found->label = value(child(row, "rename"));
            else if (const auto use = value(child(row, "use")); use == "0" || use == "1")
                found->visible = use == "1";
        }
    }
    return inputs;
}

namespace {
// Match keys only within their own table. Menu source numbers and HDMI choice
// numbers are different namespaces. Neither is a physical connector number.
const XMLElement* indexed(const XMLElement* parent, const char* tag, const std::string& index) {
    if (!parent || index.empty())
        return nullptr;
    const XMLElement* match = nullptr;
    for (auto* row = parent->FirstChildElement(tag); row; row = row->NextSiblingElement(tag)) {
        if (!row->Attribute("index", index.c_str()))
            continue;
        if (match)
            return nullptr;
        match = row;
    }
    return match;
}

std::optional<int> hdmiPort(const XMLElement* choices, const XMLElement* row) {
    const auto* hdmi = child(row, "HDMI");
    if (!hdmi || hdmi->Attribute("display", "0"))
        return {};
    const auto label = value(indexed(choices, "Item", value(hdmi)));
    if (label == "-")
        return 0;
    int port = 0;
    const auto* end = label.data() + label.size();
    const auto parsed = std::from_chars(label.data(), end, port);
    if (parsed.ec != std::errc{} || parsed.ptr != end || port < 1 || port > 99)
        return {};
    return port;
}
} // namespace

void parseHdmiAssignments(InputList& inputs, std::string_view names, std::string_view assignments) {
    for (auto& input : inputs)
        input.hdmiPort.reset();
    XMLDocument nameDoc, assignDoc;
    auto* sources = rootOf(nameDoc, names, "SourceRename");
    auto* table = rootOf(assignDoc, assignments, "InputAssign");
    auto* choices = child(child(child(table, "SelectionList"), "HDMI"), "List");
    if (!sources || !choices)
        return;
    for (auto* row = sources->FirstChildElement("Source"); row; row = row->NextSiblingElement("Source")) {
        const auto factory = value(child(row, "Default"));
        const auto* index = row->Attribute("index");
        if (factory.empty() || !index)
            continue;
        auto input = std::find_if(inputs.begin(), inputs.end(),
                                  [&](const auto& item) { return item.factoryName == factory; });
        if (input != inputs.end())
            input->hdmiPort = hdmiPort(choices, indexed(table, "Source", index));
    }
}

std::optional<Zone> parseZone(std::string_view xml) {
    XMLDocument doc;
    auto* root = rootOf(doc, xml, "rx");
    const XMLElement* reply[5]{};
    auto* cmd = root ? root->FirstChildElement() : nullptr;
    for (auto& slot : reply) {
        if (!cmd || std::string_view(cmd->Name()) != "cmd")
            return {};
        slot = cmd;
        cmd = cmd->NextSiblingElement();
    }
    if (cmd)
        return {};
    Zone zone{};
    const auto power = value(child(reply[0], "zone1"));
    if (power == "ON")
        zone.power = Power::on;
    else if (power == "OFF" || power == "STANDBY")
        zone.power = Power::standby;
    else
        return {};
    zone.input = value(child(child(reply[1], "zone1"), "source"));
    zone.volumeDb = decibels(value(child(child(reply[2], "zone1"), "volume")));
    const auto mute = value(child(reply[3], "zone1"));
    if (mute == "on" || mute == "ON")
        zone.muted = true;
    if (mute == "off" || mute == "OFF")
        zone.muted = false;
    zone.listeningMode = value(child(reply[4], "surround"));
    return zone;
}

std::optional<Signal> parseSignal(std::string_view xml) {
    XMLDocument doc;
    auto* root = rootOf(doc, xml, "rx");
    if (!root)
        return {};
    Signal result;
    bool known = false;
    for (auto* cmd = root->FirstChildElement("cmd"); cmd; cmd = cmd->NextSiblingElement("cmd")) {
        auto commandName = value(child(cmd, "name"));
        auto* list = child(cmd, "list");
        if (!list)
            continue;
        if (commandName == "GetAudioInfo") {
            result.codec = parameter(list, "signal");
            result.sampleRate = parameter(list, "fs");
            known = true;
        } else if (commandName == "GetVideoInfo") {
            result.hdmiIn = parameter(list, "hdmisigin");
            result.hdmiOut = parameter(list, "hdmisigout");
            splitRange(result.hdmiIn, result.hdrIn);
            splitRange(result.hdmiOut, result.hdrOut);
            known = true;
        } else if (commandName == "GetInputSignal") {
            result.channels = inputChannels(list);
            known = true;
        } else if (commandName == "GetSurroundParameter") {
            result.compression = setting<Compression>(list, "dyncomp", '4');
            result.loudness = setting<bool>(list, "loudness", '1');
            known = true;
        } else if (commandName == "GetAudyssey") {
            result.dynamicVolume = setting<DynamicVolume>(list, "dynamicvol", '3');
            result.dynamicEq = setting<bool>(list, "dynamiceq", '1');
            known = true;
        }
    }
    if (!known)
        return {};
    return result;
}
} // namespace denon
