import { describe, expect, it } from "vitest";
import { linkTarget, renderMarkdown } from "./markdown";

describe("renderMarkdown", () => {
  it("formats the usual Markdown", () => {
    const html = renderMarkdown("**Loss** fell to `0.41`\n\n- seed 1\n- seed 2");
    expect(html).toContain("<strong>Loss</strong>");
    expect(html).toContain("<code>0.41</code>");
    expect(html).toContain("<li>seed 1</li>");
  });

  it("never renders HTML an agent wrote", () => {
    const html = renderMarkdown('<script>alert(1)</script><img src=x onerror="alert(2)">');
    expect(html).not.toContain("<script");
    expect(html).not.toContain("<img");
    expect(html).toContain("&lt;script&gt;");
  });

  it("links only web and mail addresses", () => {
    expect(renderMarkdown("[paper](https://arxiv.org/abs/1)")).toContain('href="https://arxiv.org/abs/1"');
    expect(renderMarkdown("[x](javascript:alert(1))")).not.toContain("href");
    expect(renderMarkdown("[x](file:///etc/passwd)")).not.toContain("href");
  });
});

describe("linkTarget", () => {
  it("finds the web link a click landed on, and ignores anything else", () => {
    const box = document.createElement("div");
    box.innerHTML = '<a href="https://example.com"><b>bold</b></a><a href="/local">x</a>';
    expect(linkTarget(box.querySelector("b"))).toBe("https://example.com");
    expect(linkTarget(box.querySelectorAll("a")[1] ?? null)).toBeUndefined();
    expect(linkTarget(box)).toBeUndefined();
  });
});
