// Agent replies are Markdown. Raw HTML is never rendered (`html: false` escapes it), and
// only web and mail links become links; the chat opens them in the system browser.
import MarkdownIt from "markdown-it";

const markdown = new MarkdownIt({ html: false, linkify: true, breaks: false, typographer: false });

const allowedLink = /^(https?:|mailto:)/i;
const validateLink = markdown.validateLink.bind(markdown);
markdown.validateLink = (url: string) => allowedLink.test(url.trim()) && validateLink(url);

export function renderMarkdown(text: string): string {
  return markdown.render(text);
}

/** The link a click landed on, if it is one the chat may open. */
export function linkTarget(target: EventTarget | null): string | undefined {
  if (!(target instanceof Element)) return undefined;
  const href = target.closest("a")?.getAttribute("href") ?? "";
  return allowedLink.test(href) ? href : undefined;
}
