#include "compression_picker.h"
#include <equipment_button.h>

namespace sim {
using denon::Compression;
using puck::Key;
using puck::View;

// Input, decoder and codec determine the available levels. The reported
// current value can change independently without moving the list under a finger.
bool CompressionPicker::refreshChoices(puck::Face& face, const denon::Reading* reading) const {
    if (!picker || !picker->source.matches(reading) || denon::compressionBlock(*reading)) {
        face.closeChoices();
        return false;
    }
    face.choices.current = -1;
    for (size_t i = 0; i < picker->values.size(); ++i)
        if (picker->values[i] == reading->signal->compression)
            face.choices.current = int(i);
    return true;
}

void CompressionPicker::openChoices(puck::Face& face, const denon::Reading& reading) {
    if (denon::compressionBlock(reading))
        return;
    picker = Picker{{reading.zone, reading.signal->codec}, {}};
    ++face.listRevision;
    face.choices = {"Compression", {}, -1, face.list};
    for (const auto& option : equipment_button::compressionLevels) {
        if (!denon::compressionBlock(reading, option.value)) {
            picker->values.push_back(option.value);
            const auto* name = denon::name(option.value);
            face.choices.rows.push_back({name, {}, true, false, name});
        }
    }
    face.choices.origin = face.view == View::favorites ? View::favorites : View::home;
    face.view = View::choices;
    face.list = {0, int(picker->values.size())};
    refreshChoices(face, &reading);
    face.list.scroll(face.choices.current - puck::ListWindow::visible + 1);
}

std::optional<Compression> CompressionPicker::selection(puck::Face& face, Key key,
                                                        const denon::Reading* reading) {
    if (key == Key::back || key == Key::closeMenu) {
        face.closeChoices();
        return {};
    }
    if (key < Key::row1 || key > Key::row5 || !refreshChoices(face, reading))
        return {};
    const auto row = face.selectedRow(key);
    if (row < 0 || row >= int(picker->values.size()))
        return {};
    face.closeChoices();
    return picker->values[row];
}
} // namespace sim
