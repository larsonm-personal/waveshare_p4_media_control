#include <denon/windows.h>
#include <windows.h>
#include <winhttp.h>
#include <chrono>
#include <cstring>
#include <memory>
#include <stdexcept>
#include <utility>

namespace denon {
namespace {
using Handle = std::unique_ptr<void, decltype(&WinHttpCloseHandle)>;
Handle handle(HINTERNET value) {
    if (!value)
        throw std::runtime_error("Denon connection failed");
    return Handle(value, WinHttpCloseHandle);
}

std::string request(HINTERNET connection, const Query& query, const std::function<void()>& onSent = {}) {
    const auto start = std::chrono::steady_clock::now();
    const std::string path = query.path;
    auto req = handle(WinHttpOpenRequest(connection, query.body ? L"POST" : L"GET",
                                         std::wstring(path.begin(), path.end()).c_str(), nullptr,
                                         WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES, 0));
    DWORD disabled = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
    const DWORD length = query.body ? static_cast<DWORD>(std::strlen(query.body)) : 0;
    if (!WinHttpSetOption(req.get(), WINHTTP_OPTION_DISABLE_FEATURE, &disabled, sizeof disabled) ||
        !WinHttpSendRequest(req.get(), L"Content-Type: text/xml; charset=\"utf-8\"\r\n", DWORD(-1),
                            const_cast<char*>(query.body), length, length, 0))
        throw std::runtime_error("Denon unreachable");
    if (onSent)
        onSent();
    if (!WinHttpReceiveResponse(req.get(), nullptr))
        throw std::runtime_error("Denon unreachable");

    DWORD code = 0, size = sizeof code;
    if (!WinHttpQueryHeaders(req.get(), WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                             WINHTTP_HEADER_NAME_BY_INDEX, &code, &size, WINHTTP_NO_HEADER_INDEX) ||
        code != 200)
        throw std::runtime_error("Denon HTTP " + std::to_string(code));
    std::string body;
    char bytes[4096];
    DWORD count;
    do {
        if (!WinHttpReadData(req.get(), bytes, sizeof bytes, &count))
            throw std::runtime_error("Denon read failed");
        if (std::chrono::steady_clock::now() - start > std::chrono::seconds(5))
            throw std::runtime_error("Denon timeout");
        if (body.size() + count > maxReplyBytes)
            throw std::runtime_error("Denon reply too large");
        body.append(bytes, count);
    } while (count);
    return body;
}

struct Channel {
    // WinHTTP requires the session to outlive its connection. Members close in reverse order.
    [[maybe_unused]] Handle session;
    Handle connection;
    std::string device;
};
Channel connect(const std::string& hostname, unsigned short port, const std::string& model,
                bool needIdentity) {
    auto session = handle(WinHttpOpen(L"Denon/1.0", WINHTTP_ACCESS_TYPE_NO_PROXY, WINHTTP_NO_PROXY_NAME,
                                      WINHTTP_NO_PROXY_BYPASS, 0));
    if (!WinHttpSetTimeouts(session.get(), 1500, 1500, 1500, 2000))
        throw std::runtime_error("Denon timeout setup failed");
    const std::wstring host(hostname.begin(), hostname.end());
    auto connection = handle(WinHttpConnect(session.get(), host.c_str(), port, 0));
    std::string device;
    if (needIdentity) {
        device = request(connection.get(), identity);
        if (parseModel(device) != model)
            throw std::runtime_error("Check Denon model");
    }
    return {std::move(session), std::move(connection), std::move(device)};
}

Zone getZone(HINTERNET connection) {
    auto zone = parseZone(request(connection, mainZone));
    if (!zone)
        throw std::runtime_error("Invalid Denon reply");
    return *zone;
}
} // namespace

WindowsReceiver::WindowsReceiver(std::string host, std::string expectedModel, unsigned short port)
    : host_(std::move(host)), model_(std::move(expectedModel)), port_(port) {
    constexpr char allowed[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789.-";
    if (!port_ || model_.empty() || host_.empty() || host_.size() > 253 ||
        host_.find_first_not_of(allowed) != std::string::npos || host_.front() == '.' ||
        host_.front() == '-' || host_.find("..") != std::string::npos)
        throw std::invalid_argument(
            "Set a Denon host name or IPv4 address without a URL, path or credentials.");
}

InputList WindowsReceiver::readInputs(unsigned short menuPort) const {
    auto channel = connect(host_, port_, model_, true);
    auto inputs = parseInputs(channel.device, request(channel.connection.get(), inputSettings));
    if (inputs.empty())
        throw std::runtime_error("No Denon main-zone inputs");
    try {
        auto menu = connect(host_, menuPort, model_, false);
        const auto names = request(menu.connection.get(), sourceNames);
        parseHdmiAssignments(inputs, names, request(menu.connection.get(), inputAssign));
    } catch (const std::runtime_error&) {
        // The main-zone list is still useful if Web Control is offline.
    }
    return inputs;
}

Zone WindowsReceiver::readZone() {
    const bool needIdentity = !identified_;
    identified_ = false;
    auto channel = connect(host_, port_, model_, needIdentity);
    auto zone = getZone(channel.connection.get());
    identified_ = true;
    return zone;
}

Reading WindowsReceiver::readDetails(const Zone& before) {
    if (!canReadSignal(before))
        return {before, {}};
    const bool needIdentity = !identified_;
    identified_ = false;
    auto channel = connect(host_, port_, model_, needIdentity);
    auto connection = channel.connection.get();
    std::optional<Signal> signal;
    try {
        signal = parseSignal(request(connection, diagnostics));
    } catch (const std::runtime_error&) {
        // Some firmware lacks this endpoint. Still refresh the main zone.
    }
    auto after = getZone(connection);
    identified_ = true;
    if (!sameSignalSource(before, after))
        signal.reset();
    return {std::move(after), std::move(signal)};
}

Reading WindowsReceiver::readFor(const Command& command) {
    if (needsSignal(command))
        return read();
    return {readZone(), {}};
}

void WindowsReceiver::send(const Command& command, const Zone* expectedSource,
                           const std::function<void()>& onSent) const {
    const auto path = commandPath(command);
    if (!path)
        throw std::invalid_argument("Invalid Denon command");
    auto channel = connect(host_, port_, model_, true);
    if (expectedSource && !sameSignalSource(*expectedSource, getZone(channel.connection.get())))
        throw std::runtime_error("Denon source changed. No command sent.");
    request(channel.connection.get(), {path->c_str(), nullptr}, onSent);
}

SendResult WindowsReceiver::sendIfUnchanged(const Command& command, const Zone& expected,
                                            std::chrono::steady_clock::time_point deadline) {
    using Clock = std::chrono::steady_clock;
    const auto path = commandPath(command);
    if (!path || Clock::now() >= deadline)
        return SendResult::skipped;

    identified_ = false;
    auto outcome = SendResult::skipped;
    try {
        auto channel = connect(host_, port_, model_, true);
        const auto current = getZone(channel.connection.get());
        // In standby the receiver may retain arbitrary source and volume fields.
        // Only an explicit wake may use a confirmed standby state.
        const auto* power = std::get_if<Power>(&command);
        const bool wake = power && *power == Power::on && expected.power == Power::standby;
        if (!(wake ? current.power == Power::standby : sameControlState(expected, current)) ||
            Clock::now() >= deadline)
            return SendResult::skipped;
        request(channel.connection.get(), {path->c_str(), nullptr}, [&] { outcome = SendResult::uncertain; });
        identified_ = true;
        return SendResult::acknowledged;
    } catch (const std::runtime_error&) {
        return outcome;
    }
}
} // namespace denon
