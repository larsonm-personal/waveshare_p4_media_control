#include "image_remote.h"
#include <scene_config.h>
#include <iostream>
#include <string_view>
#include <nlohmann/json.hpp>

// Feed the desktop tools plain JSON only after the portable reader accepts it.
int main(int argc, char* argv[]) {
    try {
        // Keep potentially private IR assignments off the command line.
        const std::string_view mode = argc > 1 ? argv[1] : "";
        if (argc == 3 && (mode == "--bind" || mode == "--describe")) {
            std::string line;
            std::getline(std::cin, line);
            const auto choice = nlohmann::json::parse(line);
            image_remote::validateSelections({{argv[2], choice}});
            auto document = image_remote::readDocument(std::cin);
            using image_remote::BindingView;
            image_remote::bindSelection(document, argv[2], choice,
                                        mode == "--describe" ? BindingView::Preview : BindingView::Install);
            std::cout << document.dump() << '\n';
            return 0;
        }
        auto document = image_remote::readDocument(std::cin);
        if (mode == "--room" || mode == "--ir") {
            sim::validateRemoteSettings(document);
            auto selections = document.value("remotes", nlohmann::json::object());
            if (mode == "--ir") {
                // Keep player keys separate from the handset artwork partition.
                nlohmann::json bindings = {{"remotes", std::move(selections)}};
                if (document.contains("roku_ir"))
                    bindings["roku_ir"] = document.at("roku_ir");
                std::cout << bindings.dump() << '\n';
            } else {
                std::cout << selections.dump() << '\n';
            }
        } else {
            if (mode == "--describe")
                image_remote::describeBindings(document);
            else
                image_remote::parse(document);
            std::cout << document.dump() << '\n';
        }
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
