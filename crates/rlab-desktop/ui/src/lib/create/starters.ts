// Starting points offered on an empty prompt. The parts in angle brackets are for the
// researcher to fill in; the first one is selected when a starter is chosen.
export const STARTERS: { label: string; text: string }[] = [
  {
    label: "Reproduce a paper",
    text: "Reproduce the main result of <paper title or link>. Match the reported numbers within a reasonable tolerance, and write down every place the code or data differs from the paper.",
  },
  {
    label: "Fine-tune and compare",
    text: "Fine-tune <model> on <dataset> and compare it with the untuned baseline on <metric>. Keep the evaluation identical for both.",
  },
  {
    label: "Run an ablation",
    text: "Ablate <component> of <model or method>: which parts matter for <metric>, and by how much? Use the same seeds and budget for every variant.",
  },
];

/** Where the first `<…>` blank is, to select it for typing over. */
export function firstBlank(text: string): [number, number] | undefined {
  const start = text.indexOf("<");
  if (start < 0) return undefined;
  const end = text.indexOf(">", start);
  return end < 0 ? undefined : [start, end + 1];
}
