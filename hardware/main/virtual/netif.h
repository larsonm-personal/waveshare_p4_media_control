#pragma once
#include <cstddef>

namespace virtual_lan {
void startNetwork(const char* ip, unsigned prefix, const char* gateway);
bool transfer(const void* source, size_t bytes);
} // namespace virtual_lan
