// The substep feed on its own page, at the width the Playbook gives it, for the agents
// e2e tests: the board's Playbook embeds it in the app. `?card=<id>` picks the substep.
import "../src/app.css";
import { mount } from "svelte";
import SubstepFeed from "$lib/feed/SubstepFeed.svelte";
import QuestionPopup from "$lib/feed/QuestionPopup.svelte";
import { applyTheme } from "$lib/shell/theme.svelte";
import { installMocks } from "../src/mocks/install";

installMocks();
applyTheme();
const cardId = new URLSearchParams(location.search).get("card") ?? "r0010-smoke-run-and-vram-time";
const root = document.getElementById("app")!;
root.className = "h-full overflow-y-auto bg-bg p-6";
const column = document.createElement("div");
column.className = "mx-auto max-w-[720px]";
root.append(column);
mount(SubstepFeed, { target: column, props: { cardId } });
mount(QuestionPopup, { target: document.body });
