#include <denon/esp_idf.h>
#include <cstring>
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
    reply_.clear();
}

esp_err_t EspReader::receive(esp_http_client_event_t* event) {
    if (event->event_id != HTTP_EVENT_ON_DATA || event->data_len <= 0)
        return ESP_OK;
    auto& self = *static_cast<EspReader*>(event->user_data);
    if (self.reply_.size() + event->data_len > maxReplyBytes)
        self.overflow_ = true;
    if (!self.overflow_)
        self.reply_.append(static_cast<const char*>(event->data), event->data_len);
    return ESP_OK;
}

std::optional<std::string> EspReader::request(const Query& query) {
    reply_.clear();
    overflow_ = false;
    const auto method = query.body ? HTTP_METHOD_POST : HTTP_METHOD_GET;
    if (esp_http_client_set_url(client_, query.path) != ESP_OK ||
        esp_http_client_set_method(client_, method) != ESP_OK)
        return {};
    if (query.body) {
        // IDF 6.1 looks up Content-Type while setting the body and returns
        // ESP_ERR_NOT_FOUND if the preceding GET cleared the header.
        if (esp_http_client_set_header(client_, "Content-Type", "text/xml; charset=utf-8") != ESP_OK ||
            esp_http_client_set_post_field(client_, query.body, std::strlen(query.body)) != ESP_OK)
            return {};
    } else {
        // Changing the method alone leaves the last XML body on the handle.
        // A new client has no Content-Type header to remove.
        const auto cleared = esp_http_client_set_post_field(client_, nullptr, 0);
        if (cleared != ESP_OK && cleared != ESP_ERR_NOT_FOUND)
            return {};
    }
    if (esp_http_client_perform(client_) != ESP_OK || esp_http_client_get_status_code(client_) != 200 ||
        overflow_ || !esp_http_client_is_complete_data_received(client_)) {
        esp_http_client_close(client_);
        return {};
    }
    return std::move(reply_); // An empty HTTP 200 is a valid command acknowledgement.
}

bool EspReader::openClient() {
    if (client_)
        return true;
    if (host_.empty() || model_.empty() || !port_)
        return false;
    esp_http_client_config_t config{};
    config.host = host_.c_str();
    config.port = port_;
    config.path = identity.path;
    config.timeout_ms = 2000;
    config.disable_auto_redirect = true;
    config.max_authorization_retries = -1;
    config.event_handler = receive;
    config.user_data = this;
    client_ = esp_http_client_init(&config);
    return client_ != nullptr;
}

std::optional<std::string> EspReader::identify() {
    if (!openClient())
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
    if (!client_ && !identify())
        return {};
    auto zone = parseZone(request(mainZone).value_or(""));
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
                                        std::chrono::steady_clock::time_point deadline) {
    using Clock = std::chrono::steady_clock;
    const auto path = commandPath(command);
    if (!path || Clock::now() >= deadline)
        return SendResult::skipped;

    reset(); // Force model identification even if a previous read succeeded.
    const auto current = readZone();
    if (!current || !sameControlState(expected, *current) || Clock::now() >= deadline)
        return SendResult::skipped;

    if (request({path->c_str(), nullptr}))
        return SendResult::acknowledged;
    // The receiver may have applied the command before losing the reply.
    reset();
    return SendResult::uncertain;
}
} // namespace denon
