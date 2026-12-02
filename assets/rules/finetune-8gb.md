## Fine-tuning on an 8 GB GPU
- Estimate memory before training (`hlab vram-estimate`); leave at least 10% headroom.
- Prefer QLoRA (4-bit base) or LoRA for models above ~1B parameters; full fine-tuning only for small models.
- Use gradient checkpointing, bf16 or fp16, and gradient accumulation instead of large batches.
- Start with a smoke run of at most 50 steps: loss must fall and a checkpoint must save and reload.
- Keep checkpoints in `artifacts/`, never in git; save adapters, not merged full weights, unless asked.
- Evaluate the base model with the same harness first; it is the baseline.
