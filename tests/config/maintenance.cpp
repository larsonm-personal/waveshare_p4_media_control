#include <setup_layout.h>
#include <nlohmann/json.hpp>
#include <algorithm>
#include <cstdint>
#include <iostream>
#include <stdexcept>
#include <string_view>

namespace {
using namespace setup_layout;
using Json = nlohmann::json;
void check(bool ok) {
    if (!ok)
        throw std::runtime_error("Maintenance layout check failed");
}
template <class F> void reject(F operation, const char* file) {
    try {
        operation();
    } catch (const InvalidPage& e) {
        check(std::string_view(e.file) == file);
        return;
    }
    throw std::runtime_error("Invalid setup page accepted");
}
} // namespace

int main() try {
    auto pages = factory;
    validate(pages);
    for (auto& page : pages) {
        const auto before = page;
        for (bool locked : {false, true}) {
            auto text = render(page, locked);
            read(page, text);
            check(same(before, page));
            auto rows = Json::parse(text, nullptr, true, true);
            std::reverse(rows.begin(), rows.end());
            read(page, rows.dump());
            check(same(before, page));
            for (const auto& key : {"action", "label", "size", "center", "other"}) {
                auto bad = rows;
                bad[0][key] = "wrong";
                reject([&] { read(page, bad.dump()); }, page.live);
                check(same(before, page));
            }
            auto duplicate = rows;
            const auto first = duplicate.front();
            duplicate.push_back(first);
            reject([&] { read(page, duplicate.dump()); }, page.live);
            auto outside = rows;
            outside[0]["center"] = {INT32_MIN, 0};
            reject([&] { read(page, outside.dump()); }, page.live);
            outside[0]["center"] = {0.0, 100};
            reject([&] { read(page, outside.dump()); }, page.live);
            reject([&] { read(page, text + std::string(8192, ' ')); }, page.live);
        }
    }
    auto& details = pages.at(size_t(Id::details));
    auto row = Json::parse(render(details, false), nullptr, true, true);
    row[0]["center"] = {0, 168};
    read(details, row.dump());
    reject([&] { validate(pages); }, details.live);
    row[0]["center"] = {1, 118};
    read(details, row.dump());
    validate(pages);
    Json wheel = Json::object();
    store(wheel, pages);
    check(wheel.at("setup").size() == 1);
    Layout reopened;
    restore(wheel, reopened);
    check(same(details, reopened.at(size_t(Id::details))));
    std::cout << pages.size() << " setup pages, fixed actions and Back/Install separation passed.\n";
    return 0;
} catch (const std::exception& e) {
    std::cerr << e.what() << '\n';
    return 1;
}
