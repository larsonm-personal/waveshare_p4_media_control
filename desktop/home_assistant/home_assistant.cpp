#include "http.h"
#include <access_token.h>
#include <windows.h>
#include <winhttp.h>
#include <memory>
#include <stdexcept>

namespace sim {
namespace {
using Http = std::unique_ptr<void, decltype(&WinHttpCloseHandle)>;
Http checked(HINTERNET handle) {
    if (!handle)
        throw std::runtime_error("WinHTTP failure");
    return Http(handle, WinHttpCloseHandle);
}

ha::Reply failure() {
    switch (GetLastError()) {
    case ERROR_WINHTTP_TIMEOUT:
        return {ha::Outcome::retry, "Timed out"};
    case ERROR_WINHTTP_SECURE_FAILURE:
        return {ha::Outcome::stopSession, "Check certificate"};
    default:
        return {ha::Outcome::retry, "Connection failed"};
    }
}

ha::Reply exchange(HINTERNET connection, const std::string& id, bool tls, std::wstring header,
                   const std::wstring& path, std::string& data, const std::function<void()>& onSent) {
    const bool post = !data.empty();
    if (post)
        header += L"Content-Type: application/json\r\n";
    const auto bytes = static_cast<DWORD>(data.size());
    auto request = checked(WinHttpOpenRequest(connection, post ? L"POST" : L"GET", path.c_str(), nullptr,
                                              WINHTTP_NO_REFERER, WINHTTP_DEFAULT_ACCEPT_TYPES,
                                              tls ? WINHTTP_FLAG_SECURE : 0));
    DWORD disabled = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
    if (!WinHttpSetOption(request.get(), WINHTTP_OPTION_DISABLE_FEATURE, &disabled, sizeof disabled) ||
        !WinHttpSendRequest(request.get(), header.c_str(), static_cast<DWORD>(header.size()),
                            post ? data.data() : WINHTTP_NO_REQUEST_DATA, bytes, bytes, 0))
        return failure();
    if (onSent)
        onSent();
    if (!WinHttpReceiveResponse(request.get(), nullptr))
        return failure();
    DWORD status = 0, len = sizeof status;
    if (!WinHttpQueryHeaders(request.get(), WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                             WINHTTP_HEADER_NAME_BY_INDEX, &status, &len, WINHTTP_NO_HEADER_INDEX))
        return failure();
    if (status != 200)
        return ha::decode(id, status, {});
    // The service response lists changes. It is never a state observation.
    if (post)
        return {ha::Outcome::ok};

    const auto started = GetTickCount64();
    char buffer[8192];
    std::string body;
    DWORD read = 0;
    do {
        if (!WinHttpReadData(request.get(), buffer, sizeof buffer, &read))
            return failure();
        if (GetTickCount64() - started > 4000)
            return {ha::Outcome::retry, "Timed out"};
        if (body.size() + read > 256 * 1024)
            return {ha::Outcome::stopEntity, "Large response"};
        body.append(buffer, read);
    } while (read);
    return ha::decode(id, status, body);
}
} // namespace

ha::Reply ha_http::request(const Server& server, const std::wstring& path, const std::string& entity,
                           std::string body, const std::function<void()>& onSent) {
    try {
        wchar_t token[ha_enrollment::maxTokenBytes + 1];
        const auto length =
            GetEnvironmentVariableW(L"PUCK_HA_TOKEN", token, static_cast<DWORD>(std::size(token)));
        if (!length || length >= std::size(token) ||
            !ha_enrollment::validToken(std::wstring_view(token, length)))
            return {ha::Outcome::stopSession, "Check PUCK_HA_TOKEN"};
        const std::wstring header = std::wstring(L"Authorization: Bearer ") + token + L"\r\n";
        auto session = checked(WinHttpOpen(L"MediaPuck/0.1", WINHTTP_ACCESS_TYPE_NO_PROXY,
                                           WINHTTP_NO_PROXY_NAME, WINHTTP_NO_PROXY_BYPASS, 0));
        if (!WinHttpSetTimeouts(session.get(), 2500, 2500, 2500, 3500))
            return {ha::Outcome::stopSession, "Timeout setup failed"};
        const std::wstring host(server.host.begin(), server.host.end());
        auto connection = checked(WinHttpConnect(session.get(), host.c_str(), server.port, 0));
        return exchange(connection.get(), entity, server.tls, header, path, body, onSent);
    } catch (const std::runtime_error& ex) {
        return {ha::Outcome::retry, ex.what()};
    }
}

ha::Reply fetch(const Server& server, const std::string& id) {
    return ha_http::request(server, L"/api/states/" + std::wstring(id.begin(), id.end()), id);
}
} // namespace sim
