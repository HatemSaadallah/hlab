// The plan review inside the window frame, as the board's Playbook will embed it, with
// the fake commands. Only served by `vite --mode mock` for the e2e tests.
import "../../src/app.css";
import { mount } from "svelte";
import { applyTheme } from "$lib/shell/theme.svelte";
import { installMocks } from "../../src/mocks/install";
import PlanReviewFrame from "./PlanReviewFrame.svelte";

installMocks();
applyTheme();
mount(PlanReviewFrame, { target: document.getElementById("app")! });
