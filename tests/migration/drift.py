"""Compile deliberately mismatched generated headers outside the product tree."""

import argparse
import re
import shutil
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
BINDINGS = ROOT / "rust/bindings"
DENON = ROOT / "modules/denon/include/denon"
CHECK = """#include "puck_avr.inc"
#include <sequence.h>
#include "puck_scene.inc"
struct lv_font_t {};
lv_font_t lv_font_montserrat_14,lv_font_montserrat_16,lv_font_montserrat_18,
    lv_font_montserrat_20,lv_font_montserrat_22,lv_font_montserrat_24,lv_font_montserrat_28,
    lv_font_montserrat_32,lv_font_montserrat_36,lv_font_montserrat_48;
#include "puck_paint.inc"
#include "puck_menu.inc"
#include "puck_shortcut.inc"
namespace puck::ui {
const char* buildLabel();
struct OverlayFacts {
    PkView view;
    uint32_t slot;
    std::array<bool,4> installed;
    std::string_view title, feedback, scale;
};
}
#include "puck_pages.inc"
static_assert(sizeof(PkOp)==32 && sizeof(PkInfo)==32);
struct XY { int x, y; };
struct Shape { std::vector<XY> polygon; };
struct Profile {
    struct { int width, height; } image;
    std::vector<Shape> buttons;
};
void use_profile(puck::abi::Session& session, const Profile& p) {
    puck::abi::PreparedRegions example(session,p);
}
"""
CMAKE = """cmake_minimum_required(VERSION 3.25)
project(binding_probes LANGUAGES C CXX)
set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)
function(probe name file expected)
    set(folder "${CMAKE_CURRENT_SOURCE_DIR}/${name}")
    try_compile(ok SOURCES "${folder}/${file}" NO_CACHE
        CMAKE_FLAGS "-DINCLUDE_DIRECTORIES=${folder};${sequence}"
        C_STANDARD 11 CXX_STANDARD 17 OUTPUT_VARIABLE log)
    if(expected AND NOT ok)
        message(FATAL_ERROR "${name} failed unexpectedly. ${log}")
    elseif(NOT expected AND ok)
        message(FATAL_ERROR "${name} passed with a broken contract")
    endif()
    message(STATUS "Checked ${name}")
endfunction()
"""


def change(path, old, new):
    source = path.read_text(encoding="ascii")
    if old not in source:
        raise ValueError(f"Update probe for {path}")
    path.write_text(source.replace(old, new, 1), encoding="ascii")


def run(folder, cross, cmake):
    sequence = ROOT / "modules/sequencer"
    project = CMAKE
    generated = folder / "generated"
    subprocess.run([sys.executable, "-B", BINDINGS / "generate.py", generated], check=True)
    for name in (
        "clean",
        "layout",
        "packed",
        "field",
        "overload",
        "variant",
        "semantic",
        "geometry",
        "paint",
        "key_number",
        "menu_setting",
        "shortcut_trigger",
        "layout_field",
    ):
        base = folder / name
        shutil.copytree(generated, base)
        shutil.copytree(DENON, base / "denon")
        header = base / "denon/avr.h"
        file = base / "probe.cpp"
        for item in ("media.h", "puck.h"):
            shutil.copyfile(ROOT / "src" / item, base / item)
        for item in ("shortcuts.h", "home_bindings.h", "ir_binding.h", "equipment_button.h"):
            shutil.copyfile(ROOT / "modules/page_config" / item, base / item)
        (base / "ui").mkdir()
        for item in (ROOT / "src/ui").glob("*.h"):
            shutil.copyfile(item, base / "ui" / item.name)
        # LVGL supplies these macros. The probe uses no display headers or fonts.
        page_writer = (base / "puck_pages.inc").read_text("ascii")
        symbols = sorted(set(re.findall(r"LV_SYMBOL_[A-Z0-9_]+", page_writer)))
        stub = "".join(f'#define {s} "x"\n' for s in symbols)
        file.write_text(stub + CHECK, encoding="ascii")
        if name in {"layout", "packed"}:
            file = base / "probe.c"
            prefix = "#pragma pack(push, 1)\n" if name == "packed" else ""
            file.write_text(
                prefix + (ROOT / "tests/migration/layout.c").read_text(encoding="ascii"), encoding="ascii"
            )
        elif name == "field":
            change(header, "optional<double> volumeDb", "optional<float> volumeDb")
        elif name == "overload":
            change(header, "bool canReadSignal(", "bool canReadSignal(const Reading&);\nbool canReadSignal(")
        elif name == "variant":
            change(base / "denon/controls.h", "SetDynamicEq, MenuKey>", "SetDynamicEq, MenuKey, int>")
        elif name == "key_number":
            change(base / "ui/actions.h", "    settings,", "    inserted, settings,")
        elif name == "menu_setting":
            change(base / "ui/content.h", "screenSeconds", "changedChoices")
        elif name == "shortcut_trigger":
            change(base / "shortcuts.h", "bool ctrl =", "bool unavailable =")
        elif name == "layout_field":
            change(base / "ui/actions.h", "remoteButton", "otherButton")
        elif name == "paint":
            change(file, "lv_font_montserrat_18", "unavailable_font")
        elif name == "geometry":
            change(file, "int x, y;", "int left, top;")
        elif name == "semantic":
            abi = base / "puck_abi.h"
            match = re.search(r"#define PK_FINGERPRINT UINT64_C\((0x[0-9a-f]+)\)", abi.read_text("ascii"))
            change(abi, match[1], "0x0")
        expected = name in {"clean", "layout"}
        if cross:
            compiler = "gcc" if file.suffix == ".c" else "g++"
            standard = "c11" if compiler == "gcc" else "c++17"
            status = subprocess.run(
                [
                    f"riscv32-esp-elf-{compiler}",
                    "-march=rv32imafc",
                    "-mabi=ilp32f",
                    "-fsyntax-only",
                    f"-std={standard}",
                    "-I",
                    base,
                    "-I",
                    sequence,
                    file,
                ],
                check=False,
                capture_output=True,
                text=True,
            )
            if (status.returncode == 0) != expected:
                raise RuntimeError(f"Unexpected result for {name}\n{status.stderr}")
            print(f"Checked RV32 {name}")
        else:
            project += f"probe({name} {file.name} {'TRUE' if expected else 'FALSE'})\n"
    if not cross:
        (folder / "CMakeLists.txt").write_text(project, encoding="ascii")
        subprocess.run(
            [cmake, "-S", folder, "-B", folder / "out", f"-Dsequence={sequence.as_posix()}"], check=True
        )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--p4", action="store_true", help="use the ESP-IDF SDK shell")
    parser.add_argument("--cmake", default="cmake")
    args = parser.parse_args()
    with TemporaryDirectory() as temp:
        run(Path(temp), args.p4, args.cmake)
