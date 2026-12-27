#pragma once
#include "home_assistant.h"
#include <functional>

// Internal WinHTTP plumbing shared by the state reader and optional switch writer.
namespace sim::ha_http {
ha::Reply request(const Server& server, const std::wstring& path, const std::string& entity,
                  std::string body = {}, const std::function<void()>& onSent = {});
} // namespace sim::ha_http
