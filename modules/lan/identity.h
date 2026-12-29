#pragma once
#include <string>

namespace lan {
// PEM credentials for one device. No common firmware key or private build input.
struct Identity {
    std::string certificate, key;
    enum class Type { p256, rsa2048 };
    bool generate(const std::string& name, Type type = Type::p256);
};
} // namespace lan
