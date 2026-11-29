<script lang="ts">
  // Area: feed. A question from any agent pops up over the window, whichever card is
  // selected: the question, its options and a free answer. Later (or Escape) keeps it
  // waiting in its agent's conversation. Each new question also gets a desktop
  // notification, in case Assay is not in front.
  import { untrack } from "svelte";
  import { Dialog } from "bits-ui";
  import { MessageCircleQuestion } from "@lucide/svelte";
  import QuestionForm from "$lib/chat/QuestionForm.svelte";
  import { commands } from "$lib/ipc/bindings";
  import { act, Live } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import { createAnnouncer, desktopNotify } from "./announce";
  import { putOff } from "./later.svelte";
  import { forgetSettled, questionKey } from "./waiting";

  const waiting = new Live(() => commands.waitingQuestions());
  const announce = createAnnouncer(desktopNotify);

  $effect(() => {
    const questions = waiting.data;
    if (!questions) return;
    announce(questions);
    untrack(() => forgetSettled(putOff, questions));
  });

  const current = $derived(waiting.data?.find((question) => !putOff.has(questionKey(question))));
  const count = $derived(waiting.data?.length ?? 0);

  function later() {
    if (current) putOff.add(questionKey(current));
  }

  async function answer(typed: string, selected: string | null, attachments: string[]) {
    if (!current) return undefined;
    const { card, requestId } = current;
    return act(() => commands.answerQuestion(card, requestId, typed, selected, attachments));
  }
</script>

<Dialog.Root open={current !== undefined} onOpenChange={(open) => !open && later()}>
  <Dialog.Portal>
    <Dialog.Overlay class="fixed inset-0 z-50 bg-bg/75 backdrop-blur-[2px] data-[state=open]:animate-[fade-in_160ms_ease-out]" />
    {#if current}
      <Dialog.Content
        interactOutsideBehavior="ignore"
        onEscapeKeydown={(event) => {
          event.preventDefault();
          later();
        }}
        class="fixed top-1/2 left-1/2 z-[51] max-h-[86vh] w-[min(600px,92vw)] -translate-x-1/2 -translate-y-1/2 overflow-y-auto rounded-2xl border border-warning/40 bg-surface p-6 shadow-panel data-[state=open]:animate-[pop-in_180ms_ease-out]"
      >
        <div class="flex items-center gap-2 text-[12px]">
          <span class="flex items-center gap-1.5 rounded-full bg-warning/15 px-2 py-0.5 font-medium text-warning">
            <MessageCircleQuestion size={13} /> Question
          </span>
          <span class="min-w-0 truncate text-muted" title={current.from}>from {current.from}</span>
          {#if count > 1}<span class="shrink-0 text-faint tabular-nums">· {count} waiting</span>{/if}
        </div>
        {#if current.question.header}<p class="mt-3 text-[12px] font-medium tracking-wide text-muted uppercase">{current.question.header}</p>{/if}
        <Dialog.Title class="selectable mt-1.5 mb-4 text-[16px] leading-snug font-semibold">{current.question.text}</Dialog.Title>
        <Dialog.Description class="sr-only">An agent waits for your answer.</Dialog.Description>
        {#key questionKey(current)}
          <QuestionForm question={current.question} onanswer={answer} large hint="The agent waits until you answer. Later keeps it waiting in its chat.">
            {#snippet secondary()}
              <Button variant="ghost" size="sm" onclick={later}>Later</Button>
            {/snippet}
          </QuestionForm>
        {/key}
      </Dialog.Content>
    {/if}
  </Dialog.Portal>
</Dialog.Root>

<style>
  @keyframes -global-fade-in {
    from {
      opacity: 0;
    }
  }
  @keyframes -global-pop-in {
    from {
      opacity: 0;
      transform: translateY(6px) scale(0.98);
    }
  }
</style>
