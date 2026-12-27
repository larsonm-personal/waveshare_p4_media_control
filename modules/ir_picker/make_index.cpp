#include "core/builder.hpp"
#include <iostream>

int main(int argc, char** argv) {
    if (argc != 3) {
        std::cerr << "Usage: puck_ir_index IR_FOLDER OUTPUT.bin\n";
        return 2;
    }
    bh::Index index;
    bh::BuildReport report;
    if (!bh::buildIndex(argv[1], index, report)) {
        std::cerr << report.error << '\n';
        return 1;
    }
    if (!index.save(argv[2])) {
        std::cerr << "Could not write the Beamhound index.\n";
        return 1;
    }
    std::cout << index.remotes.size() << " of " << report.files << " profiles indexed, "
              << report.powerDecoded << " decoded Power, " << report.powerRaw << " raw Power only\n";
}
