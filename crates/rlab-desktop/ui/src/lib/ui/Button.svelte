<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  type Props = HTMLButtonAttributes & {
    variant?: "primary" | "secondary" | "ghost" | "danger";
    size?: "sm" | "md";
    busy?: boolean;
    children?: Snippet;
  };
  let { variant = "secondary", size = "md", busy = false, disabled, class: extra = "", children, ...rest }: Props = $props();

  const variants = {
    primary: "bg-accent text-accent-fg hover:brightness-110 shadow-[0_0_0_1px_rgb(0_0_0/0.1)]",
    secondary: "bg-surface-2 text-text border border-line hover:bg-surface-3 hover:border-line-strong",
    ghost: "text-muted hover:text-text hover:bg-surface-2",
    danger: "bg-danger/12 text-danger border border-danger/30 hover:bg-danger/20",
  };
  const sizes = { sm: "h-7 px-2.5 text-[12.5px] gap-1.5 rounded-md", md: "h-8.5 px-3.5 text-[13px] gap-2 rounded-lg" };
</script>

<button
  type="button"
  class="inline-flex shrink-0 items-center justify-center font-medium whitespace-nowrap transition-[background,border-color,color,filter] duration-150 disabled:pointer-events-none disabled:opacity-45 {variants[variant]} {sizes[size]} {extra}"
  disabled={disabled || busy}
  aria-busy={busy}
  {...rest}
>
  {#if busy}
    <span class="size-3.5 animate-spin rounded-full border-2 border-current border-r-transparent"></span>
  {/if}
  {@render children?.()}
</button>
