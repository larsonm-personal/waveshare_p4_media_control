"""Read public metadata only. No package downloads, checkout changes or installs."""

import json
import re
from concurrent.futures import ThreadPoolExecutor
from http.client import HTTPException
from urllib.parse import quote
from urllib.request import Request, urlopen


def dependencies(pins):
    for name, source in pins["github"].items():
        yield "github", name, source["ref"]
    for group in ("idf", "python", "npm"):
        for name, version in pins[group].items():
            yield group, name, version
    # LVGL needs to be available through both FetchContent and Component Manager.
    yield "idf", "lvgl/lvgl", pins["github"]["lvgl"]["ref"].removeprefix("v")


def metadata(url):
    request = Request(url, headers={"User-Agent": "media-puck-dependency-check"})
    with urlopen(request, timeout=15) as response:
        return json.load(response)


def version_key(value):
    # Include Espressif packaging revisions (1.7.19~2). Compare 6.1 and 6.1.0 equally.
    match = re.fullmatch(r"v?(\d+)\.(\d+)(?:\.(\d+))?(?:~(\d+))?", value)
    if not match:
        raise ValueError(f"Unexpected release {value!r}")
    return tuple(map(int, match.groups("0")))


def candidate(source, name, current, pins):
    if source == "python":
        return metadata(f"https://pypi.org/pypi/{name}/json")["info"]["version"]
    if source == "npm":
        return metadata(f"https://registry.npmjs.org/{quote(name, safe='@')}/latest")["version"]
    if source == "idf":
        data = metadata(f"https://components-file.espressif.com/components/{name}.json")
        releases = [
            entry["version"]
            for entry in data["versions"]
            if not entry.get("yanked") and re.fullmatch(r"\d+\.\d+\.\d+(?:~\d+)?", entry["version"])
        ]
        return max(releases, key=version_key)
    repo = pins["github"][name]["repo"]
    url = f"https://api.github.com/repos/{repo}"
    if len(current) == 40:
        head = metadata(url + "/commits/HEAD")["sha"]
        if not re.fullmatch("[a-f0-9]{40}", head):
            raise ValueError("Invalid repository head")
        return head
    if name == "esp_idf_ram":
        # The RAM fixtures deliberately track a separate SDK maintenance line.
        series = current.rsplit(".", 1)[0] + "."
        return max(
            (
                release["tag_name"]
                for release in metadata(url + "/releases?per_page=100")
                if release["tag_name"].startswith(series)
                and not release["prerelease"]
                and not release["draft"]
            ),
            key=version_key,
        )
    return metadata(url + "/releases/latest")["tag_name"]


def check_updates(pins):
    def lookup(item):
        source, name, current = item
        try:
            latest = candidate(source, name, current, pins)
            if len(current) == 40:
                status = "different HEAD" if current != latest else "current"
            else:
                old, new = version_key(current), version_key(latest)
                status = "newer" if new > old else "ahead" if new < old else "current"
        except (HTTPException, OSError, KeyError, TypeError, ValueError) as exc:
            return "unknown", str(exc)
        return status, latest

    items = list(dependencies(pins))
    failed = changed = 0
    with ThreadPoolExecutor(max_workers=5) as pool:
        for (source, name, current), (status, result) in zip(items, pool.map(lookup, items), strict=True):
            if status == "current":
                continue
            if status == "unknown":
                failed += 1
            else:
                changed += 1
            print(f"{source:7} {name:29} {status:15} {current} -> {result}")
    print(f"{len(items)} checked, {changed} different, {failed} unknown. No pins changed.")
    return int(failed > 0)
