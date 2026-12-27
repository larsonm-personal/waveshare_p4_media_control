#pragma once
#include <string>
namespace sim {
struct DialDefaults;
}
namespace puck {
struct Face;
std::string liveVectors(const Face& current);
std::string dialVectors(const Face& current, const sim::DialDefaults* draft = nullptr);
} // namespace puck
