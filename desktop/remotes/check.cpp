#include "image_remote.h"
#include <iostream>
#include <string_view>
#include <nlohmann/json.hpp>

// Feed the desktop tools plain JSON only after the portable reader accepts it.
int main(int argc, char* argv[]) {
    try {
        const auto document = image_remote::readDocument(std::cin);
        if (argc == 2 && std::string_view(argv[1]) == "--room") {
            const auto selections = document.value("remotes", nlohmann::json::object());
            image_remote::validateSelections(selections);
            std::cout << selections.dump() << '\n';
        } else {
            image_remote::parse(document);
            std::cout << document.dump() << '\n';
        }
    } catch (const std::exception& e) {
        std::cerr << e.what() << '\n';
        return 1;
    }
}
