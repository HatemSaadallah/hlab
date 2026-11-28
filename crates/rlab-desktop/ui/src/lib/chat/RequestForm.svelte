<script lang="ts">
  // What an agent waits on, in its conversation: a question to answer or skip, or a tool it
  // wants permission for, with exactly what it would run.
  import { MessageCircleQuestion, ShieldQuestion } from "@lucide/svelte";
  import { commands, type PendingRequest } from "$lib/ipc/bindings";
  import { act } from "$lib/ipc/live.svelte";
  import Button from "$lib/ui/Button.svelte";
  import QuestionForm from "./QuestionForm.svelte";

  let { cardId, request, more = 0 }: { cardId: string; request: PendingRequest; more?: number } = $props();

  let error = $state<string>();
  let busy = $state<"allow" | "deny">();

  async function resolve(allow: boolean) {
    busy = allow ? "allow" : "deny";
    error = await act(() => commands.resolveRequest(cardId, request.requestId, allow));
    busy = undefined;
  }

  const answer = (typed: string, selected: string | null) =>
    act(() => commands.answerQuestion(cardId, request.requestId, typed, selected));
</script>

<section class="rounded-xl border border-warning/35 bg-warning/[0.05] p-3.5" aria-label="Waiting for you">
  {#if request.kind === "question"}
    <p class="flex items-center gap-1.5 text-[11.5px] font-medium text-warning">
      <MessageCircleQuestion size={13} /> It asks you
      {#if more > 0}<span class="text-faint">· {more} more after this</span>{/if}
    </p>
    {#if request.question.header}<p class="mt-1 text-[12px] text-muted">{request.question.header}</p>{/if}
    <p class="selectable mt-1 mb-3 text-[13.5px] font-medium">{request.question.text}</p>
    {#key request.requestId}
      <QuestionForm question={request.question} onanswer={answer} hint="The agent waits until you answer.">
        {#snippet secondary()}
          <Button variant="ghost" size="sm" busy={busy === "deny"} onclick={() => resolve(false)}>Skip</Button>
        {/snippet}
      </QuestionForm>
    {/key}
  {:else}
    <p class="flex items-center gap-1.5 text-[11.5px] font-medium text-warning">
      <ShieldQuestion size={13} /> It asks for permission
      {#if more > 0}<span class="text-faint">· {more} more after this</span>{/if}
    </p>
    <p class="mt-1 text-[13.5px] font-medium">Allow it? {request.action}</p>
    <p class="text-[12px] text-faint">Tool: {request.tool}</p>
    <pre class="selectable mt-2 max-h-[180px] overflow-auto rounded-lg border border-line bg-bg px-3 py-2 font-mono text-[11.5px] leading-relaxed text-muted">{request.input}</pre>
    {#if error}<p role="alert" class="mt-2 text-[12px] text-danger">{error}</p>{/if}
    <div class="mt-3 flex justify-end gap-2">
      <Button variant="secondary" size="sm" busy={busy === "deny"} onclick={() => resolve(false)}>Deny</Button>
      <Button variant="primary" size="sm" busy={busy === "allow"} onclick={() => resolve(true)}>Allow</Button>
    </div>
  {/if}
  {#if request.kind === "question" && error}<p role="alert" class="mt-2 text-[12px] text-danger">{error}</p>{/if}
</section>
