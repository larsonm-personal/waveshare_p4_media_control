#include <denon/esp_idf.h>
#include <cstring>
#include <netinet/tcp.h>
#include <utility>

namespace denon {
EspReader::EspReader(std::string host, std::string expectedModel, uint16_t port)
    : host_(std::move(host)), model_(std::move(expectedModel)), port_(port) {}

EspReader::~EspReader() {
    reset();
}

void EspReader::reset() {
    if (client_)
        esp_http_client_cleanup(client_);
    client_ = nullptr;
}

// Deviceinfo.xml on the AVR-X3900H uses HTTP/1.0 with no Content-Length.
// IDF's stream reader tells the HTTP parser about a clean TCP FIN. The
// perform() path in IDF 6.1 reports that same response as incomplete.
std::optional<std::string> EspReader::readReply() {
    const auto length = esp_http_client_fetch_headers(client_);
    if (length < 0 || length > static_cast<int64_t>(maxReplyBytes) ||
        esp_http_client_get_status_code(client_) != 200)
        return {};

    std::string reply;
    reply.reserve(length);
    char buffer[512];
    for (;;) {
        const int count = esp_http_client_read(client_, buffer, sizeof(buffer));
        if (count < 0 || reply.size() + count > maxReplyBytes)
            return {};
        if (!count)
            break;
        reply.append(buffer, count);
    }
    // An early close on a length-delimited or chunked response is still an error.
    if (!esp_http_client_is_complete_data_received(client_))
        return {};
    return reply; // An empty HTTP 200 is a valid command acknowledgement.
}

std::optional<std::string> EspReader::request(const Query& query) {
    const auto method = query.body ? HTTP_METHOD_POST : HTTP_METHOD_GET;
    const int length = query.body ? std::strlen(query.body) : 0;
    if (esp_http_client_set_url(client_, query.path) != ESP_OK ||
        esp_http_client_set_method(client_, method) != ESP_OK)
        return {};
    if (query.body) {
        if (esp_http_client_set_header(client_, "Content-Type", "text/xml; charset=utf-8") != ESP_OK)
            return {};
    } else {
        esp_http_client_delete_header(client_, "Content-Type");
    }

    std::optional<std::string> reply;
    if (esp_http_client_open(client_, length) == ESP_OK) {
        // IDF sends headers and the small XML body separately. Avoid waiting
        // for a delayed TCP acknowledgement between the two parts of a POST.
        if (length) {
            const int enabled = 1;
            setsockopt(esp_http_client_get_socket(client_), IPPROTO_TCP, TCP_NODELAY, &enabled,
                       sizeof(enabled));
        }
        if (!length || esp_http_client_write(client_, query.body, length) == length)
            reply = readReply();
    }
    if (!reply || !esp_http_client_is_persistent_connection(client_))
        esp_http_client_close(client_);
    return reply;
}

bool EspReader::openClient() {
    if (client_)
        return true;
    if (host_.empty() || !port_)
        return false;
    esp_http_client_config_t config{};
    config.host = host_.c_str();
    config.port = port_;
    config.path = identity.path;
    config.timeout_ms = 2000;
    config.disable_auto_redirect = true;
    config.max_authorization_retries = -1;
    client_ = esp_http_client_init(&config);
    return client_ != nullptr;
}

std::optional<std::string> EspReader::probeModel(const std::string& host) {
    EspReader probe(host, {});
    if (!probe.openClient())
        return {};
    const auto reply = probe.request(identity);
    if (!reply)
        return {};
    return parseModel(*reply);
}

std::optional<std::string> EspReader::identify() {
    if (model_.empty() || !openClient())
        return {};
    auto device = request(identity);
    if (!device || parseModel(*device) != model_) {
        reset();
        return {};
    }
    return device;
}

InputList EspReader::readInputs(uint16_t menuPort) {
    auto device = identify();
    if (!device)
        return {};
    auto inputs = parseInputs(*device, request(inputSettings).value_or(""));
    if (inputs.empty()) {
        reset();
        return {};
    }
    EspReader menu(host_, model_, menuPort);
    if (!menu.openClient())
        return inputs;
    const auto names = menu.request(sourceNames);
    if (names)
        parseHdmiAssignments(inputs, *names, menu.request(inputAssign).value_or(""));
    return inputs;
}

std::optional<Zone> EspReader::readZone() {
    const bool reused = client_ != nullptr;
    if (!reused && !identify())
        return {};
    auto reply = request(mainZone);
    if (!reply && reused) {
        // An idle keep-alive socket may have closed between polls.
        // Reidentify on a fresh connection and retry this read only.
        reset();
        if (!identify())
            return {};
        reply = request(mainZone);
    }
    auto zone = parseZone(reply.value_or(""));
    if (!zone)
        reset();
    return zone;
}

std::optional<Reading> EspReader::readDetails(const Zone& before) {
    if (!client_)
        return {};
    if (!canReadSignal(before))
        return Reading{before, {}};
    auto signal = parseSignal(request(diagnostics).value_or(""));
    auto after = readZone();
    if (!after)
        return {};
    if (!sameSignalSource(before, *after))
        signal.reset();
    return Reading{std::move(*after), std::move(signal)};
}

std::optional<Reading> EspReader::read() {
    const auto zone = readZone();
    if (!zone)
        return {};
    return readDetails(*zone);
}

SendResult EspReceiver::sendIfUnchanged(const Command& command, const Zone& expected,
                                        std::chrono::steady_clock::time_point deadline,
                                        const std::function<bool()>& cancelled,
                                        const Signal* expectedSignal) {
    using Clock = std::chrono::steady_clock;
    const auto path = commandPath(command);
    if (!path || Clock::now() >= deadline || (cancelled && cancelled()))
        return SendResult::skipped;

    reset(); // Force model identification even if a previous read succeeded.
    const auto current = readZone();
    if (!current || current->power != expected.power)
        return SendResult::skipped;
    // A standby receiver has no live signal, volume or mute to compare.
    // Only an explicit power goal may proceed from that observation.
    if (const auto* power = std::get_if<Power>(&command)) {
        if (*power == current->power)
            return SendResult::skipped;
    } else if (!sameControlState(expected, *current))
        return SendResult::skipped;
    if (needsSignal(command)) {
        const auto live = readDetails(*current);
        if (!live || !sameControlState(expected, live->zone) || !matches(*live, command).has_value() ||
            (expectedSignal && (!live->signal || expectedSignal->codec != live->signal->codec)))
            return SendResult::skipped;
    }
    // Cancellation and the deadline are checked again after the blocking preflight.
    if (Clock::now() >= deadline || (cancelled && cancelled()))
        return SendResult::skipped;

    if (request({path->c_str(), nullptr}))
        return SendResult::acknowledged;
    // The receiver may have applied the command before losing the reply.
    reset();
    return SendResult::uncertain;
}
} // namespace denon
