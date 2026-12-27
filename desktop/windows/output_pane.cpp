#include "output_pane.h"
#include <algorithm>

namespace sim {
namespace {
constexpr COLORREF backgroundColor = RGB(10, 20, 27);
constexpr int capacity = 200;
} // namespace

OutputPane::~OutputPane() {
    if (font)
        DeleteObject(font);
    if (background)
        DeleteObject(background);
}

void OutputPane::attach(HWND parent, int top, int width, int height) {
    background = CreateSolidBrush(backgroundColor);
    font = CreateFontW(-16, 0, 0, 0, FW_NORMAL, FALSE, FALSE, FALSE, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY,
                       FIXED_PITCH, L"Consolas");
    const auto instance = GetModuleHandleW(nullptr);
    constexpr auto child = WS_CHILD | WS_VISIBLE;
    title = CreateWindowW(L"STATIC", L"   OUTPUT LOG     /     Most recent 200 events",
                          child | SS_CENTERIMAGE | WS_CLIPSIBLINGS, 0, top, width, 32, parent, nullptr,
                          instance, nullptr);
    auto clearButton = CreateWindowW(L"BUTTON", L"Clear", child | BS_FLAT, width - 88, top + 3, 76, 26,
                                     parent, reinterpret_cast<HMENU>(INT_PTR(clearId)), instance, nullptr);
    SetWindowPos(clearButton, HWND_TOP, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    text = CreateWindowW(L"EDIT", L"", child | WS_VSCROLL | ES_MULTILINE | ES_READONLY | ES_AUTOVSCROLL, 0,
                         top + 32, width, height - 32, parent, nullptr, instance, nullptr);
    for (auto window : {title, clearButton, text})
        SendMessageW(window, WM_SETFONT, reinterpret_cast<WPARAM>(font), FALSE);
    SendMessageW(text, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, MAKELPARAM(24, 12));
    refresh();
}

HBRUSH OutputPane::colors(HDC dc, HWND control) const {
    SetBkColor(dc, backgroundColor);
    SetTextColor(dc, control == title ? RGB(119, 242, 206) : RGB(211, 228, 237));
    return background;
}

bool OutputPane::contains(int x, int y) const {
    RECT rect;
    return text && GetWindowRect(text, &rect) && PtInRect(&rect, {x, y});
}

void OutputPane::append(const std::string& line) {
    const int size = MultiByteToWideChar(CP_UTF8, 0, line.data(), int(line.size()), nullptr, 0);
    auto& next = lines.emplace_back(size, L' ');
    MultiByteToWideChar(CP_UTF8, 0, line.data(), int(line.size()), next.data(), size);
    int removed = 0;
    if (lines.size() > capacity) {
        removed = int(lines.front().size()) + 2;
        lines.pop_front();
    }
    if (text)
        refresh(removed);
}

void OutputPane::refresh(int removed) {
    // Keep a selection or a scrolled-back viewport stable while the worker logs.
    SCROLLINFO scroll{sizeof(SCROLLINFO), SIF_ALL};
    GetScrollInfo(text, SB_VERT, &scroll);
    DWORD start = 0, end = 0;
    SendMessageW(text, EM_GETSEL, reinterpret_cast<WPARAM>(&start), reinterpret_cast<LPARAM>(&end));
    const bool follow = start == end && scroll.nPos + int(scroll.nPage) > scroll.nMax;
    const auto first = SendMessageW(text, EM_LINEINDEX, SendMessageW(text, EM_GETFIRSTVISIBLELINE, 0, 0), 0);
    std::wstring body;
    for (const auto& line : lines) {
        if (!body.empty())
            body += L"\r\n";
        body += line;
    }
    SendMessageW(text, WM_SETREDRAW, FALSE, 0);
    SetWindowTextW(text, body.c_str());
    if (follow || !scroll.nPage) {
        SendMessageW(text, EM_SETSEL, body.size(), body.size());
        SendMessageW(text, WM_VSCROLL, SB_BOTTOM, 0);
    } else {
        SendMessageW(text, EM_SETSEL, std::max(0, int(start) - removed), std::max(0, int(end) - removed));
        const auto row = SendMessageW(text, EM_LINEFROMCHAR, std::max(0, int(first) - removed), 0);
        SendMessageW(text, EM_LINESCROLL, 0, row - SendMessageW(text, EM_GETFIRSTVISIBLELINE, 0, 0));
    }
    SendMessageW(text, WM_SETREDRAW, TRUE, 0);
    InvalidateRect(text, nullptr, TRUE);
}

void OutputPane::clear() {
    lines.clear();
    SetWindowTextW(text, L"");
}
} // namespace sim
