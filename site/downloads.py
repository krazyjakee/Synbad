"""Resolve versioned package links in the Pages artifact using release metadata."""
import json
import re
import sys
from pathlib import Path


def resolve(html, release):
    version = release["tag_name"].removeprefix("v")
    if not re.fullmatch(r"\d+\.\d+\.\d+", version):
        raise ValueError("Expected a stable release")
    assets = {asset["name"] for asset in release["assets"]}

    def package(match):
        old_version, filename = match.groups()
        filename = filename.replace(old_version, version)
        if filename not in assets:
            raise ValueError(f"Missing release asset {filename}")
        return f"/releases/download/v{version}/{filename}"

    result, count = re.subn(r'/releases/download/v([\d.]+)/([^"]+)', package, html)
    if count != 5:
        raise ValueError(f"Expected five platform download links, found {count}")
    result, count = re.subn(
        r'<span id="version">v[\d.]+</span>',
        f'<span id="version">v{version}</span>',
        result,
    )
    if count != 1:
        raise ValueError(f"Expected one visible download version, found {count}")
    return result


if __name__ == "__main__":
    index, metadata = map(Path, sys.argv[1:])
    index.write_text(resolve(index.read_text(), json.loads(metadata.read_text())))
