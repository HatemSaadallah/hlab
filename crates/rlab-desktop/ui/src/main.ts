import "./app.css";
import { mount } from "svelte";
import App from "./App.svelte";
import { pauseMotionInBackground } from "$lib/shell/motion";
import { applyTheme } from "$lib/shell/theme.svelte";

async function start() {
  // Fake data for Playwright and browser design work; never part of a real build.
  if (import.meta.env.MODE === "mock") {
    const { installMocks } = await import("./mocks/install");
    installMocks();
  }
  applyTheme();
  pauseMotionInBackground();
  mount(App, { target: document.getElementById("app")! });
}

void start();
