#include "home_assistant.h"
#include <windows.h>
#include <winhttp.h>
#include <memory>
#include <stdexcept>

namespace sim {
namespace {
using Http = std::unique_ptr<void, decltype(&WinHttpCloseHandle)>;
Http checked(HINTERNET handle) {
    if (!handle) throw std::runtime_error("WinHTTP failure");
    return Http(handle,WinHttpCloseHandle);
}

ha::Reply failure() {
    switch (GetLastError()) {
    case ERROR_WINHTTP_TIMEOUT: return {ha::Outcome::retry, "Timed out"};
    case ERROR_WINHTTP_SECURE_FAILURE: return {ha::Outcome::stopSession, "Check certificate"};
    default: return {ha::Outcome::retry, "Connection failed"};
    }
}

ha::Reply getState(HINTERNET connection, const std::string& id, bool tls, const std::wstring& header) {
    const auto path = L"/api/states/" + std::wstring(id.begin(),id.end());
    auto request = checked(WinHttpOpenRequest(connection,L"GET",path.c_str(),nullptr,
        WINHTTP_NO_REFERER,WINHTTP_DEFAULT_ACCEPT_TYPES,tls ? WINHTTP_FLAG_SECURE : 0));
    DWORD disabled = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
    if (!WinHttpSetOption(request.get(),WINHTTP_OPTION_DISABLE_FEATURE,&disabled,sizeof disabled) ||
        !WinHttpSendRequest(request.get(),header.c_str(),static_cast<DWORD>(header.size()),
                            WINHTTP_NO_REQUEST_DATA,0,0,0) ||
        !WinHttpReceiveResponse(request.get(),nullptr))
        return failure();
    DWORD status = 0, len = sizeof status;
    if (!WinHttpQueryHeaders(request.get(),WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            WINHTTP_HEADER_NAME_BY_INDEX,&status,&len,WINHTTP_NO_HEADER_INDEX))
        return failure();
    if (status != 200) return ha::decode(id, status, {});

    const auto started = GetTickCount64();
    char buffer[8192];
    std::string body;
    DWORD read = 0;
    do {
        if (!WinHttpReadData(request.get(),buffer,sizeof buffer,&read))
            return failure();
        if (GetTickCount64() - started > 4000) return {ha::Outcome::retry, "Timed out"};
        if (body.size()+read > 256*1024) return {ha::Outcome::stopEntity, "Large response"};
        body.append(buffer,read);
    } while (read);
    return ha::decode(id, status, body);
}
} // namespace

ha::Reply fetch(const Server& ep, const std::string& id) {
    try {
        wchar_t token[4096];
        const auto length = GetEnvironmentVariableW(L"PUCK_HA_TOKEN",token,4096);
        if (!length || length >= 4096 || std::wcspbrk(token,L"\r\n"))
            return {ha::Outcome::stopSession, "Check PUCK_HA_TOKEN"};
        const std::wstring header = std::wstring(L"Authorization: Bearer ") + token + L"\r\n";
        auto session = checked(WinHttpOpen(L"MediaPuck/0.1",WINHTTP_ACCESS_TYPE_NO_PROXY,
            WINHTTP_NO_PROXY_NAME,WINHTTP_NO_PROXY_BYPASS,0));
        if (!WinHttpSetTimeouts(session.get(),2500,2500,2500,3500))
            return {ha::Outcome::stopSession, "Timeout setup failed"};
        const std::wstring host(ep.host.begin(),ep.host.end());
        auto connection = checked(WinHttpConnect(session.get(),host.c_str(),ep.port,0));
        return getState(connection.get(),id,ep.tls,header);
    } catch (const std::runtime_error& ex) {
        return {ha::Outcome::retry, ex.what()};
    }
}
} // namespace sim
