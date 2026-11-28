// Grouping and filtering the board's cards: pure functions, tested in cards.test.ts.
import type { CardRow, CardStatus } from "$lib/ipc/bindings";
import { cardStatus } from "$lib/status";

export type CardGroup = { status: CardStatus; label: string; cards: CardRow[] };

/** Cards matching `query` (title, id or step), grouped by status, most urgent first. */
export function groupCards(cards: CardRow[], query = ""): CardGroup[] {
  const needle = query.trim().toLowerCase();
  const matching = needle
    ? cards.filter((card) => [card.title, card.id, card.step].some((text) => text.toLowerCase().includes(needle)))
    : cards;
  const groups = new Map<CardStatus, CardRow[]>();
  for (const card of matching) {
    const group = groups.get(card.status) ?? [];
    group.push(card);
    groups.set(card.status, group);
  }
  return [...groups.entries()]
    .sort(([a], [b]) => cardStatus[a].order - cardStatus[b].order)
    .map(([status, cards]) => ({ status, label: cardStatus[status].label, cards }));
}

/** The card after (`step` 1) or before (`step` -1) `current` in the order shown. */
export function neighbour(groups: CardGroup[], current: string | null | undefined, step: 1 | -1): string | undefined {
  const order = groups.flatMap((group) => group.cards.map((card) => card.id));
  if (order.length === 0) return undefined;
  const at = current ? order.indexOf(current) : -1;
  if (at === -1) return step === 1 ? order[0] : order[order.length - 1];
  return order[Math.min(order.length - 1, Math.max(0, at + step))];
}
