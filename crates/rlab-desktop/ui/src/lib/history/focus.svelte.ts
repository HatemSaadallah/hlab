// Where the Timeline should open: set by a playbook step's "Open in Timeline", taken (and
// cleared) by the Timeline once it shows that step.
import type { TimelineFilter } from "$lib/ipc/bindings";

export const timelineFocus = $state({
  step: null as string | null,
  filter: null as TimelineFilter | null,
});

/** Open the Timeline at `step`, under `filter`. */
export function focusTimeline(step: string, filter: TimelineFilter) {
  timelineFocus.step = step;
  timelineFocus.filter = filter;
}
