## Experiment hygiene
- Every run is started by `run.sh` from a frozen `config.yaml`; nothing important lives only in a notebook or a shell history.
- Set and record every seed (Python, NumPy, torch, data loader workers). Report results over at least three seeds when the budget allows.
- Split data before any preprocessing is fitted. Fit scalers, tokenizers' statistics, feature selection and hyperparameters on training data only.
- Never look at the test split to choose anything. Use validation data for model selection; touch test once, at the end.
- Log metrics as JSON lines to `$RLAB_METRICS` with a `step` field, from the start of the run.
- Compare against the baseline under the same data, budget, and number of seeds.
- Record the environment (`uv.lock`, CUDA, driver, GPU) with every run.
