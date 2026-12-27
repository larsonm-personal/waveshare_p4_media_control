#include <display/admin_theme.h>
#include <theme_config.h>
#include <nlohmann/json.hpp>
#include <fstream>
#include <iostream>
#include <stdexcept>

int main(int argc, char** argv) try {
    if (argc != 2)
        return 1;
    const auto doc = nlohmann::json::parse(std::ifstream(argv[1]));
    const auto theme = page_config::readTheme(doc.at("display").at("theme"));
    const auto css = puck::AdminTheme{theme}.css();
    std::cout << css << '\n';
    const auto config = page_config::writeTheme(theme);
    auto check = [&](const std::string& name, const std::string& expected) {
        const auto value = "--" + name + ":" + expected + ";";
        if (css.find(value) == std::string::npos)
            throw std::runtime_error("Missing " + value);
    };
    for (const auto& [key, value] : config.at("colors").items()) {
        const auto name = key == "text"        ? "fg"
                          : key == "secondary" ? "dim"
                          : key == "border"    ? "line"
                          : key == "on_accent" ? "on-accent"
                                               : key;
        check(name, value.get<std::string>());
    }
    for (const auto& [key, value] : config.at("fonts").items())
        check(key, value.dump() + "px");
    check("radius", std::to_string(theme.buttonRadius) + "px");
    check("meter", std::to_string(theme.progressHeight) + "px");

    const puck::AdminTheme sparse{
        page_config::readTheme({{"colors", {{"button", "#000000"}}}, {"button_radius", 0}})};
    if (sparse.button || sparse.css().find("--radius:0px;") == std::string::npos ||
        sparse.background != puck::AdminTheme{}.background || sparse.dial.accent != puck::defaultTheme.accent)
        return 1;
} catch (const std::exception& error) {
    std::cerr << error.what() << '\n';
    return 1;
}
