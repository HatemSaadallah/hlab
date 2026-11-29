// Questions put off with "Later", by `questionKey`. They stay answerable in their agent's
// conversation; the pop-up only stops asking. Settled ones are forgotten (`forgetSettled`),
// since a later question may reuse their request id.
import { SvelteSet } from "svelte/reactivity";

export const putOff = new SvelteSet<string>();
