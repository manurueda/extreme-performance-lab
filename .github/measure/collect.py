#!/usr/bin/env python3
"""Puts the records and the samples of an experiment into two files, without anything else that a run leaves.

    collect.py LAB EXPERIMENT OUT

What programs printed stays where it was: only numbers, labels and versions go out.
"""

import json
import pathlib
import sys

lab, experiment, out = pathlib.Path(sys.argv[1]), sys.argv[2], pathlib.Path(sys.argv[3])
records = []
for file in (lab / "data/runs").glob("*/run.json"):
    record = json.loads(file.read_text())
    if record.get("experiment") == experiment:
        records.append((record["order"], record["copies"], record["repetition"], record["run_id"], file.parent, record))
records.sort(key=lambda one: one[:4])
if not records:
    sys.exit(f"{experiment} has no records")
with open(out / f"{experiment}.jsonl", "w") as whole, open(out / f"{experiment}.samples.jsonl", "w") as samples:
    for *_, folder, record in records:
        record.pop("files", None)
        record.pop("gone", None)
        whole.write(json.dumps(record, ensure_ascii=False, separators=(",", ":")) + "\n")
        measures = folder / "measures.jsonl"
        for line in measures.read_text().splitlines() if measures.exists() else []:
            line = {"run_id": record["run_id"], "arm": record["arm"], **json.loads(line)}
            samples.write(json.dumps(line, ensure_ascii=False, separators=(",", ":")) + "\n")
if not (out / f"{experiment}.samples.jsonl").stat().st_size:
    (out / f"{experiment}.samples.jsonl").unlink()
print(f"{experiment}: {len(records)} records")
