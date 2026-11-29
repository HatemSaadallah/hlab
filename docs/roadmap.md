# Roadmap

What Assay needs next, in order, and why. Each item lists what "done" means. Built from
running Assay on a real reproduction study (logs, failures, the researcher's requests),
from published findings on research agents, and from profiling the app.

## Principles

- **Results must be traceable and hard to fake.** Published benchmarks find coding agents
  often report invalid or invented results after a failure. Every number that reaches a
  report should trace to a run that Assay started, with untouched outputs.
- **The researcher decides; agents never wait silently.** A question, a full queue or a
  stalled agent is visible at once, and an answer always reaches its agent.
- **Compute is shared and limited.** Respect per-user job limits, quotas and login rate
  limits; never overwrite another run's files.
- **Running projects keep working.** Machine-facing names (`rlab` command, `.rlab/`,
  `RLAB_*`) change only with a migration.

## A. Reliability while research runs

1. ~~Cluster submission queue~~ (done). When `sbatch` refuses a job for a per-user limit
   (`QOSMaxSubmitJobPerUserLimit` and the like), the run is kept as *waiting to submit*
   instead of failing. Assay submits it when the target has room (it already polls the
   queue) and tells the agent when it starts.
   *Done:* agents no longer report "blocked" over a full queue; the Compute tab counts
   these runs as waiting.
2. ~~One login per host for agents too~~ (done). Agents' own `ssh`/`scp`/`rsync` calls get the
   same shared connection as Assay's, through an `ssh` shim on the agent's `PATH`.
   *Done:* repeated agent logins to a cluster reuse one connection.
3. ~~Stall warnings~~ (done). A substep queued for a slot, or working with no new event, for too
   long shows as needing attention, with what it is waiting for.
   *Done:* a queued or silent agent is visible within minutes, not hours.
4. ~~Late answers reach the agent~~ (done: an answer after the turn ended is sent as a message).

## B. Research integrity (for theses and papers)

1. ~~Run fingerprints~~ (done). When a run ends, its wrapper records a keyed hash (HMAC, key in
   the personal config) of the files the run wrote. Gates and the checker treat metrics
   whose fingerprint is missing or wrong as unverified.
   *Done:* a metrics file written or edited by an agent cannot back a claim.
2. ~~Claims into the write-up~~ (done). `rlab claims export` writes the checked claims as LaTeX
   macros (`\assayclaim{card}{claim}`) and JSON, with the run, seed count and spread.
   *Done:* every number in the thesis text can come from a checked claim.
3. ~~Reproducibility package~~ (done). `rlab package` bundles the commit, lock file, configs,
   run records, metrics, figures, decision log and claim table, with a filled-in
   reproducibility checklist (REFORMS / NeurIPS items the records can answer).
   *Done:* one archive answers "how was this number produced".

## G. From the research on research agents

Benchmarks (EXP-Bench, ResearchGym, PaperBench) find end-to-end autonomous research
rarely succeeds; human-guided work does better, automated reviewers overrate quality and
miss flawed experiments, agents can search thousands of analyses (p-hacking at scale),
results depend on which model did the analysis, and long studies need inspectable,
branchable records. Assay's answers:

1. ~~Review the plan before the first full run~~ (done). The checker reads an experiment's
   config, run script, hypothesis, budget, target and hardware (and the smoke run's
   timing) before compute is spent; a full run needs a passing plan review for the
   current config.
2. ~~Forking-paths ledger and sign-off~~ (done). Each claim says how many distinct
   configurations and runs its card tried; a claim reaches the write-up only after the
   researcher signs it off.
3. ~~Second analyst~~ (done). Another backend recomputes a card's claims from the same run
   outputs; disagreements are shown, measuring how much a result depends on the model.
4. ~~Hypothesis ledger~~ (done: the Findings tab; hypotheses are read from the plan's tables). One view from hypothesis to experiments, evidence, claims and
   verdict (design in Figma first).

## C. Compute

1. ~~Hugging Face Jobs as a target~~ (done; the cost question appears as the agent's question rather than a separate dialog) (designed in Figma): storage-bucket sync, jobs per
   run, logs and metrics back, cancel, spending rules (default GPU, ask above a cost, stop
   at a cap), and the Compute view (plan, who pays, GPU prices, jobs and their cost).
   Estimates come from each target's measured epoch time: the first pilot showed an A100
   job slower than a cluster GPU slice for this workload.
   *Done:* an agent can run on Hugging Face within the researcher's rules.

## D. Interface

1. ~~Select several steps and right-click~~ (done; Hold is the same as Stop, and model and effort stay in the Work menu because they are shared per backend) (designed in Figma): Start, Stop, Hold,
   Run on, Model, Effort, Check again, Reopen, Open runs, Copy names.
2. ~~Model change while an agent works~~, ~~open files in an editor~~,
   ~~resizable graph~~ (done).

## E. Performance

1. ~~Stepped animations, motion paused in the background, slower cluster polling, smaller
   startup bundle~~ (done; re-measure after a restart).
2. ~~Monitor without re-reading the project every 4 seconds~~ (done): reload cards only when
   their files change.

## F. Publishing

1. **README** for Assay: what it is, screenshots, install, the research workflow.
2. **History cleanup** (generic test data in every past commit) before the repository
   goes public; needs a force-push the researcher approves.
3. **Full rename** of machine-facing names (`assay` command, folder migration) after
   current studies finish.
