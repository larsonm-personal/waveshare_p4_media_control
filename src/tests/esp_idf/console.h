#pragma once
#include <unistd.h>

namespace dial_test {
// Read at most one complete command without waiting for a whole line.
class Console {
public:
    const char* poll() {
        char c;
        while (read(STDIN_FILENO, &c, 1) == 1) {
            if (c == '\n' || c == '\r') {
                if (!used)
                    continue;
                line[used] = 0;
                used = 0;
                return line;
            }
            if (used < sizeof(line) - 1)
                line[used++] = c;
        }
        return nullptr;
    }

private:
    char line[40]{};
    size_t used = 0;
};
} // namespace dial_test
