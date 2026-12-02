// Pause every animation while the window is hidden, minimized or in the background:
// nothing there is being watched, and each animated frame costs a repaint.

/** Whether motion should stop, given the window's visibility and focus. */
export function shouldPause(hidden: boolean, focused: boolean): boolean {
  return hidden || !focused;
}

export function pauseMotionInBackground(doc: Document = document, win: Window = window): void {
  const update = () => doc.documentElement.classList.toggle("paused", shouldPause(doc.hidden, doc.hasFocus()));
  doc.addEventListener("visibilitychange", update);
  win.addEventListener("focus", update);
  win.addEventListener("blur", update);
  update();
}
