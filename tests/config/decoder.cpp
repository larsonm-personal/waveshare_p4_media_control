// Boundary behavior of the public file reader. Syntax is independent of
// whether the parsed value is a valid wheel, page, role or action.
#include <local_document.h>
#include <puck_documents.hpp>
#include <nlohmann/json.hpp>
#include <iostream>
#include <sstream>
#include <string>
#include <vector>

namespace {
struct Case {
    const char* label{};
    std::string input;
    const char* expected{};
};
std::string read(const std::string& bytes) {
    std::istringstream in(bytes);
    try {
        return local_document::read(in, true).dump();
    } catch (const std::exception&) {
        return {};
    }
}
bool isolation(puck::abi::Documents& reader) {
    using namespace puck::abi;
    Session device;
    auto& job = reader.session();
    PkBatch batch{};
    PkReply reply{};
    for (const auto kind : {PK_EVENT_TICK, PK_EVENT_REVIEW, PK_EVENT_SERVICE, PK_EVENT_DIRECT,
                            PK_EVENT_SCENE_START, PK_EVENT_VIEWER, PK_EVENT_RECEIVER, PK_EVENT_TOUCH}) {
        batch.kind = kind;
        if (job.tryStep(batch, reply) != PK_STATUS_UNAVAILABLE)
            return false;
    }
    PkDocument q{};
    PkDocumentReport report{};
    PkField entries[4]{};
    uint8_t bytes[64]{};
    q.version = PK_FORMAT_DOCUMENTS;
    q.operation = PK_DOCUMENT_LOAD;
    q.section = PK_SECTION_VALUE;
    q.index = writable(entries);
    q.decoded = writable(bytes);
    q.text = token(R"({"x":1})");
    q.base = UINT64_C(0x100000001);
    q.expected = 1;
    auto run = [&] { return job.exchange(PK_EVENT_DOCUMENT, 1, q, report); };
    if (device.exchange(PK_EVENT_DOCUMENT, 0, q, report) != PK_STATUS_UNAVAILABLE || run() ||
        report.diagnostic != PK_DIAGNOSTIC_STALE || report.base != q.base || report.records)
        return false;
    q.expected = q.base;
    if (run() || report.diagnostic || report.records != 3 || report.base != q.base ||
        entries[2].kind != PK_FIELD_UNSIGNED || entries[2].first != 1)
        return false;
    q.index.bytes = sizeof(PkField);
    if (run() != PK_STATUS_CAPACITY)
        return false;
    q.index = {bytes + 1, sizeof(PkField)};
    q.decoded = writable(entries);
    if (run() != PK_STATUS_INVALID)
        return false;
    q.index = q.decoded;
    if (run() != PK_STATUS_INVALID)
        return false;
    q.index = writable(entries);
    q.decoded = writable(q);
    if (run() != PK_STATUS_INVALID)
        return false;
    q.decoded = writable(report);
    if (run() != PK_STATUS_INVALID)
        return false;
    q.decoded = writable(bytes);
    q.text = borrowed(bytes);
    if (run() != PK_STATUS_INVALID)
        return false;
    q.text = token(R"({"a":1,"\u0061":2})");
    if (run() || report.diagnostic != PK_DIAGNOSTIC_DUPLICATE || !report.offset || report.records)
        return false;
    q.text = token("// ok\nnull");
    if (run() || report.diagnostic != PK_DIAGNOSTIC_SYNTAX)
        return false;
    q.flags = PK_DOCUMENT_FLAG_COMMENTS;
    if (run() || report.diagnostic || report.records != 1 || entries[0].kind != PK_FIELD_NULL)
        return false;
    ++q.version;
    if (run() != PK_STATUS_INVALID)
        return false;
    return reader.load("true") == true;
}
} // namespace
int main() {
    using namespace std::string_literals;
    std::vector<Case> cases{
        {"bom", "\xef\xbb\xbf{\"version\":4}", R"({"version":4})"},
        {"comment", "/* hello */ {\"a\":true}//ok", R"({"a":true})"},
        {"comment string", R"({"a":"a//b/*c*/"})", R"({"a":"a//b/*c*/"})"},
        {"array", R"([1,"x",false,null])", R"([1,"x",false,null])"},
        {"object enum", R"({"on":{}})", R"({"on":{}})"},
        {"duplicate", R"({"version":4,"version":5})", ""},
        {"escaped duplicate", R"({"a":0,"\u0061":2})", ""},
        {"same key in child", R"({"a":{"a":1}})", R"({"a":{"a":1}})"},
        {"sibling objects", R"([{"a":1},{"a":2}])", R"([{"a":1},{"a":2}])"},
        {"same prefix", R"({"a":1,"aa":2})", R"({"a":1,"aa":2})"},
        {"plus", "+1", ""},
        {"leading zero", "01", ""},
        {"fraction", ".5", ""},
        {"empty fraction", "1.", ""},
        {"empty exponent", "0e+", ""},
        {"exponent", "1.0e+2", "100.0"},
        {"overflow", "1.0e+500", ""},
        {"negative zero", "-0", "0"},
        {"wide signed", "-9223372036854775808", "-9223372036854775808"},
        {"wide unsigned", "18446744073709551615", "18446744073709551615"},
        {"tiny number", "1e-1000", "0.0"},
        {"decimal", "-40.5", "-40.5"},
        {"dense list", "[[[]],0,[],{},1]", "[[[]],0,[],{},1]"},
        {"nonfinite", "NaN", ""},
        {"trailing byte", "true false", ""},
        {"trailing NUL", "{}\0more"s, "{}"},
        {"embedded NUL", "\"x\0y\""s, ""},
        {"escaped zero", R"("x\u0000y")", R"("x\u0000y")"},
        {"surrogate pair", R"("\uD834\uDD1E")", "\"\xf0\x9d\x84\x9e\""},
        {"unmatched high", R"("\uD800")", ""},
        {"unmatched low", R"("\uDFFF")", ""},
        {"overlong UTF-8", "\"\xc0\x80\"", ""},
        {"short UTF-8", "\"\xc3\"", ""},
        {"unterminated comment", "{}/*", ""},
        {"trailing comma", "[true,]", ""},
        {"max depth", std::string(16, '[') + "1" + std::string(16, ']'), "[[[[[[[[[[[[[[[[1]]]]]]]]]]]]]]]]"},
        {"empty at max depth", std::string(17, '[') + std::string(17, ']'),
         "[[[[[[[[[[[[[[[[[]]]]]]]]]]]]]]]]]"},
        {"too deep", std::string(17, '[') + "1" + std::string(17, ']'), ""},
    };
    unsigned failures{};
    puck::abi::Documents reader;
    if (!isolation(reader)) {
        std::cerr << "Document session isolation or ownership failed\n";
        return 1;
    }
    for (const auto& c : cases) {
        const auto result = read(c.input);
        std::string rust;
        try {
            rust = reader.load(c.input).dump();
        } catch (const std::invalid_argument&) {
        }
        // Raw NUL used to hide a trailing payload from the stream reader.
        const auto expected = std::string_view(c.label) == "trailing NUL" ? "" : c.expected;
        if (rust != expected) {
            std::cerr << c.label << " Rust mismatch [" << rust << "]\n";
            ++failures;
        }
        if (result != c.expected) {
            std::cerr << c.label << " mismatch [" << result << "]\n";
            ++failures;
        }
    }
    std::cout << cases.size() << " decoder cases, " << failures << " mismatches\n";
    return failures == 0 ? 0 : 1;
}
