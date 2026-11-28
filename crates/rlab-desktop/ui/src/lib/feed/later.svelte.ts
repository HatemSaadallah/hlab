// Questions put off with "Later". They stay answerable in their agent's conversation; the
// pop-up only stops asking. A request id is never reused, so the set needs no clean-up
// beyond the window's life.
import { SvelteSet } from "svelte/reactivity";

export const putOff = new SvelteSet<string>();
