## Shared clusters (HPC / Slurm)
- Never run heavy work on login nodes; submit with `hlab run --target <slurm-target>`.
- Request only the resources the job needs (GPUs, memory, time); set a realistic `--time`.
- Smoke-test locally or with a short job before submitting long ones.
- Write large outputs to the scratch/work directory of the target, and fetch only what is needed.
- Ask the researcher before submitting any job that uses more than the agreed budget.
