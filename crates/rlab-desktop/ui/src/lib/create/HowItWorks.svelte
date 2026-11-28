<script lang="ts">
  // The three steps from a prompt to running agents, shown in a new project.
  import { ListChecks, MessageSquareText, Rocket } from "@lucide/svelte";

  const steps = [
    { icon: MessageSquareText, title: "Describe the goal", detail: "Say what you want to find out, with any constraints, papers or data." },
    { icon: ListChecks, title: "Review the plan", detail: "Check each step. Select steps to send the planner a note, and it revises the plan." },
    { icon: Rocket, title: "Approve and start", detail: "Agents take the first substeps. Each one is checked independently before the next starts." },
  ];
</script>

<section aria-label="How it works" class="mt-4 grid gap-3 border-t border-line pt-6 sm:grid-cols-3">
  {#each steps as step, index (step.title)}
    {@const Icon = step.icon}
    <div class="flex flex-col gap-2">
      <div class="flex items-center gap-2">
        <span class="grid size-7 place-items-center rounded-lg bg-surface-2 text-muted"><Icon size={14} /></span>
        <span class="text-[11.5px] font-semibold text-faint tabular-nums">0{index + 1}</span>
      </div>
      <p class="text-[13px] font-medium">{step.title}</p>
      <p class="text-[12.5px] leading-relaxed text-muted">{step.detail}</p>
    </div>
  {/each}
</section>
