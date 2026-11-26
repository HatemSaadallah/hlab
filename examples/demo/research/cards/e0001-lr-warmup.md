---
id: e0001-lr-warmup
kind: experiment
title: Linear LR warmup for small-batch ViT
playbook: experiment
step: prereg
status: implement
gates:
  G0: pass
  G1: fail@1
baseline: v0003-baseline-eval
---
Does a 500-step linear warmup reduce early loss spikes at batch size 32?
