#pragma once
#include <hid_report_parser.h>
#include <cstddef>
#include <cstdint>
#include <cstring>

namespace media_keys {
// Keep the HID parser private. GATT supplies the report ID separately, while
// the parser expects it as the first byte on numbered devices.
class InputReport {
public:
    bool configure(hid::Collection* fields, const std::uint8_t* descriptor, std::size_t size) {
        hid::ReportSizeScanner<hid::SCAN_INPUT, std::uint16_t, 0> ids;
        if (hid::DescriptorParser{}.Parse(descriptor, size, &ids))
            return false;
        numbered = ids.MaxReportID(hid::ReportType::input) != 0;
        return parser.Init(fields, descriptor, size) == 0;
    }

    bool parse(std::uint8_t id, const std::uint8_t* data, std::size_t size) {
        if (!data || !size || size >= sizeof packet || numbered != (id != 0))
            return false;
        if (id) {
            packet[0] = id;
            std::memcpy(packet + 1, data, size);
            data = packet;
            ++size;
        }
        return parser.Parse(data, size) == 0;
    }

private:
    hid::SelectiveInputReportParser parser;
    std::uint8_t packet[1 + 512]{}; // ID plus one GATT characteristic value.
    bool numbered = false;
};
} // namespace media_keys
