import json
from pathlib import Path

import pytest
from pydantic import ValidationError

from {package}.config import load_config
from {package}.tracking import MetricsWriter


def test_metrics_writer_appends_one_json_line_per_step(tmp_path: Path) -> None:
    path = tmp_path / "metrics.jsonl"
    with MetricsWriter(path) as writer:
        writer.log(1, loss=0.5)
        writer.log(2, loss=0.25)
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    assert [row["step"] for row in rows] == [1, 2]
    assert rows[1]["loss"] == 0.25


def test_config_rejects_unknown_keys(tmp_path: Path) -> None:
    path = tmp_path / "config.yaml"
    path.write_text("seed: 1\nsplits: {train: a, val: b, test: c}\nsede: 2\n")
    with pytest.raises(ValidationError):
        load_config(path)


def test_config_loads_seed_and_splits(tmp_path: Path) -> None:
    path = tmp_path / "config.yaml"
    path.write_text("seed: 7\nsplits: {train: a, val: b, test: c}\n")
    config = load_config(path)
    assert config.seed == 7
    assert config.splits.test == "c"
