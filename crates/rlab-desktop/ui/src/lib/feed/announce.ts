// A desktop notification for each new question, in case rlab is not in front. Each
// request is announced once, however often the list of waiting questions is fetched.
import { isPermissionGranted, requestPermission, sendNotification } from "@tauri-apps/plugin-notification";
import type { WaitingQuestionView } from "$lib/ipc/bindings";

export type Notify = (title: string, body: string) => void;

export function createAnnouncer(notify: Notify): (waiting: WaitingQuestionView[]) => void {
  const announced = new Set<string>();
  return (waiting) => {
    for (const question of waiting) {
      if (announced.has(question.requestId)) continue;
      announced.add(question.requestId);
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
