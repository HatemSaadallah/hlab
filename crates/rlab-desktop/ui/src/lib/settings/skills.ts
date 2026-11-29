// Helpers for the Skills tab: turning one skill on or off for one role in the form, and
// showing skill names the way people read them. Which skills a role gets by default and
// what a backend can honour are decided in Rust.
import type { RoleId, SkillsForm } from "$lib/ipc/bindings";

export function isOn(form: SkillsForm, role: RoleId, id: string): boolean {
  return form[role].includes(id);
}

/** The form with `id` switched on or off for `role`; ids stay sorted, as Rust saves them. */
export function toggled(form: SkillsForm, role: RoleId, id: string, on: boolean): SkillsForm {
  const rest = form[role].filter((other) => other !== id);
  const next = on ? [...rest, id].sort() : rest;
  return { ...form, [role]: next };
}

/** How many of `ids` the role has on. */
export function countOn(form: SkillsForm, role: RoleId, ids: string[]): number {
  return ids.filter((id) => form[role].includes(id)).length;
}

/** `test-driven-development` → "Test-driven development". */
export function skillTitle(name: string): string {
  const words = name.split(/[-_]+/).filter(Boolean);
  if (words.length === 0) return name;
  const text = words.join(" ");
  const titled = text[0]!.toUpperCase() + text.slice(1);
  // Keep the familiar hyphen in compounds like "test-driven".
  return titled.replace(/^(\w+) driven\b/i, "$1-driven");
}
