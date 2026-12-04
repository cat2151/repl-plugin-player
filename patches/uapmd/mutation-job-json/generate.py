"""Allow JSON null and other scalar payloads in UAPMD mutation job replies."""

from pathlib import Path
import subprocess
import sys


ORIGINAL = 'result.setMember("result", choc::json::parse(job->resultJson));'
REPLACEMENT = 'result.setMember("result", choc::json::parseValue(job->resultJson));'


def transform(source):
    original_count = source.count(ORIGINAL)
    fixed_count = source.count(REPLACEMENT)
    if original_count == 1 and fixed_count == 0:
        return source.replace(ORIGINAL, REPLACEMENT)
    if original_count == 0 and fixed_count == 1:
        return source
    raise ValueError(
        f"expected one original or fixed job result parser, "
        f"found {original_count} original and {fixed_count} fixed"
    )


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
