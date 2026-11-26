"""Run configuration, loaded from a YAML file and validated before anything runs."""

from pathlib import Path

import yaml
from pydantic import BaseModel, ConfigDict


class Splits(BaseModel):
    """Where each data split lives. Splits are fixed before any preprocessing."""

    model_config = ConfigDict(extra="forbid")

    train: str
    val: str
    test: str


class RunConfig(BaseModel):
    """Every setting a run depends on. Unknown keys are an error, not a silent typo."""

    model_config = ConfigDict(extra="forbid")

    seed: int
    splits: Splits
    params: dict[str, float | int | str | bool] = {}


def load_config(path: Path) -> RunConfig:
    with path.open() as handle:
        raw = yaml.safe_load(handle)
    return RunConfig.model_validate(raw)
