"""Allow JSON null and other scalar payloads in UAPMD mutation job replies."""

from pathlib import Path
import subprocess
import sys


ORIGINAL = 'result.setMember("result", choc::json::parse(job->resultJson));'
REPLACEMENT = 'result.setMember("result", choc::json::parseValue(job->resultJson));'


def transform(source):
    count = source.count(ORIGINAL)
    if count != 1 or REPLACEMENT in source:
        raise ValueError(f"expected one original job result parser, found {count}")
    return source.replace(ORIGINAL, REPLACEMENT)


def main():
    source, destination, checkout = map(Path, sys.argv[1:])
    try:
        updated = transform(source.read_text(encoding="utf-8"))
        if not destination.exists() or destination.read_text(encoding="utf-8") != updated:
            destination.parent.mkdir(parents=True, exist_ok=True)
            destination.write_text(updated, encoding="utf-8", newline="\n")
    except (OSError, ValueError) as error:
        revision = subprocess.run(["git", "-C", str(checkout), "rev-parse", "HEAD"],
                                  capture_output=True, text=True, check=False).stdout.strip()
        report = Path(__file__).with_name("README.md")
        raise SystemExit(f"mutation-job-json: {source}: {error}; upstream {revision or 'unknown'}; see {report}")


if __name__ == "__main__":
    main()
