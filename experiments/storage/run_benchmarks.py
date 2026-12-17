"""Generate fixtures, run independent benchmark processes and verify their output."""
from pathlib import Path
import hashlib
import json
import statistics
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
DATA = ROOT / "data"
BINARY = ROOT / "target" / "release" / "edutor-storage-bench"
SIZES = (100_000, 1_000_000, 10_000_000)
REPEATS = int(sys.argv[1]) if len(sys.argv) > 1 else 3


def digest(path):
    with path.open("rb") as fp:
        return hashlib.file_digest(fp, "sha256").hexdigest()


def execute(mode, input_path, output_path, rows):
    output = subprocess.check_output(
        [str(BINARY), mode, str(input_path), str(output_path), str(rows)],
        text=True,
    )
    result = {}
    for line in output.splitlines():
        key, value = line.split("=", 1)
        result[key] = float(value) if key.endswith("_ms") else int(value)
    result["output_sha256"] = digest(output_path)
    output_path.unlink()
    return result


def main():
    DATA.mkdir(exist_ok=True)
    records = []
    for rows in SIZES:
        input_path = DATA / f"measurements-{rows}.csv"
        subprocess.run(
            [str(BINARY), "generate", str(input_path), str(rows)],
            check=True,
        )
        print(f"{rows:,} rows, {input_path.stat().st_size:,} bytes", flush=True)
        for repeat in range(REPEATS):
            # Alternate execution order to reduce systematic page-cache bias.
            order = ("file", "rope") if repeat % 2 == 0 else ("rope", "file")
            outcomes = {}
            for mode in order:
                result = execute(mode, input_path, DATA / f"{mode}-output.csv", rows)
                outcomes[mode] = result
                record = {
                    "rows": rows,
                    "input_bytes": input_path.stat().st_size,
                    "repeat": repeat + 1,
                    "mode": mode,
                    **result,
                }
                records.append(record)
                print(json.dumps(record), flush=True)
            for key in ("read_bytes", "read_checksum", "matches", "output_sha256"):
                assert outcomes["file"][key] == outcomes["rope"][key], (rows, repeat, key)
        input_path.unlink()
    (ROOT / "results.json").write_text(json.dumps(records, indent=2) + "\n")
    for rows in SIZES:
        for mode in ("file", "rope"):
            group = [r for r in records if r["rows"] == rows and r["mode"] == mode]
            summary = {
                key: round(statistics.median(r[key] for r in group), 3)
                for key in group[0]
                if key.endswith("_ms") or key == "peak_rss_kib"
            }
            print(rows, mode, summary)


if __name__ == "__main__":
    main()
