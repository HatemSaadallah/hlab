// A desktop notification for each new question, in case Assay is not in front. Each
// question is announced once while it waits, however often the list is fetched.
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import type { WaitingQuestionView } from "$lib/ipc/bindings";
import { forgetSettled, questionKey } from "./waiting";

export type Notify = (title: string, body: string) => void;

export function createAnnouncer(notify: Notify): (waiting: WaitingQuestionView[]) => void {
  const announced = new Set<string>();
  return (waiting) => {
    forgetSettled(announced, waiting);
    for (const question of waiting) {
      const key = questionKey(question);
      if (announced.has(key)) continue;
      announced.add(key);
      notify(`${question.from} asks`, question.question.text);
    }
  };
}

let permitted: Promise<boolean> | undefined;

/** The system notification, asking for permission the first time. A refusal or a missing
 *  notification service only loses the extra alert: the pop-up in the window stays. */
export const desktopNotify: Notify = (title, body) => {
  permitted ??= isPermissionGranted()
    .then((granted) => granted || requestPermission().then((answer) => answer === "granted"))
    .catch(() => false);
  void permitted.then((granted) => {
    if (granted) sendNotification({ title, body });
  });
};
