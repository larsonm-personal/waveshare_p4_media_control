#pragma once
#include <windows.h>
#include <deque>
#include <string>

namespace sim {
// Owned by the UI thread. The dial's framebuffer and tap map stay unchanged.
class OutputPane {
public:
    static constexpr int clearId = 401;
    ~OutputPane();
    void attach(HWND parent, int top, int width, int height);
    void append(const std::string& line);
    void clear();
    HBRUSH colors(HDC dc, HWND control) const;
    bool contains(int x, int y) const;

private:
    void refresh(int removed = 0);
    std::deque<std::wstring> lines;
    HWND title = nullptr, text = nullptr;
    HBRUSH background = nullptr;
    HFONT font = nullptr;
};
} // namespace sim
