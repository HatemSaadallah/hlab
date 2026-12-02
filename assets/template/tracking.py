"""Metrics as JSON lines, one object per logged step, in the file hlab gives each run."""

import json
import os
import time
from pathlib import Path
from types import TracebackType


class MetricsWriter:
    """Append metrics to `$HLAB_METRICS` (or `path`), flushing every line."""

    def __init__(self, path: Path | None = None) -> None:
        target = path or Path(os.environ.get("HLAB_METRICS", "metrics.jsonl"))
        target.parent.mkdir(parents=True, exist_ok=True)
        self._file = target.open("a")

    def log(self, step: int, **metrics: float) -> None:
        record = {"step": step, "time": time.time(), **metrics}
        self._file.write(json.dumps(record) + "\n")
        self._file.flush()

    def close(self) -> None:
        self._file.close()

    def __enter__(self) -> "MetricsWriter":
        return self

    def __exit__(
        self,
        exc_type: type[BaseException] | None,
        exc: BaseException | None,
        traceback: TracebackType | None,
    ) -> None:
        self.close()
