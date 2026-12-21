import { expect, test } from "./test-fixtures.js";

const siteUrl = "https://codesesh.xingkaixin.me";

const locales = [
  { route: "/", language: "en", canonical: `${siteUrl}/` },
  { route: "/zh/", language: "zh-CN", canonical: `${siteUrl}/zh/` },
  { route: "/ja/", language: "ja", canonical: `${siteUrl}/ja/` },
] as const;

for (const locale of locales) {
  test(`${locale.language} route serves its language and links the other locales`, async ({
    page,
  }) => {
    await page.goto(locale.route);

    await expect(page.locator("html")).toHaveAttribute("lang", locale.language);
    await expect(page.locator('link[rel="canonical"]')).toHaveAttribute("href", locale.canonical);
    await expect(page.locator('link[rel="alternate"][hreflang="en"]')).toHaveAttribute(
      "href",
      `${siteUrl}/`,
    );
    await expect(page.locator('link[rel="alternate"][hreflang="zh-CN"]')).toHaveAttribute(
      "href",
      `${siteUrl}/zh/`,
    );
    await expect(page.locator('link[rel="alternate"][hreflang="ja"]')).toHaveAttribute(
      "href",
      `${siteUrl}/ja/`,
    );
    await expect(page.locator('link[rel="alternate"][hreflang="x-default"]')).toHaveAttribute(
      "href",
      `${siteUrl}/`,
    );
    await expect(page.locator('header .desktop-languages a[aria-current="page"]')).toHaveAttribute(
      "href",
      locale.route,
    );
  });
}

test("copies the install command with the clipboard API", async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, "clipboard", {
      configurable: true,
      value: {
        writeText: (value: string) => {
          Reflect.set(window, "__copiedCommand", value);
          return Promise.resolve();
        },
      },
    });
  });
  await page.goto("/");

  const copy = page.locator(".hero [data-copy-command]");
  await copy.click();

  await expect(copy.locator("[data-copy-text]")).toHaveText("Copied");
  await expect
    .poll(() =>
      page.evaluate(() => ("__copiedCommand" in window ? window.__copiedCommand : undefined)),
    )
    .toBe("npx codesesh");

  await page.locator("#cta-install-panel-npm [data-copy-command]").click();
  await expect
    .poll(() =>
      page.evaluate(() => ("__copiedCommand" in window ? window.__copiedCommand : undefined)),
    )
    .toBe("npx codesesh@latest");
});

test("motion toggle pauses animations, persists across reloads, and resumes", async ({ page }) => {
  await page.goto("/");

  const toggle = page.locator("[data-motion-toggle]");
  const stage = page.locator("[data-hero-stage]");

  await expect(page.locator("html")).not.toHaveAttribute("data-motion", "paused");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");

  await toggle.focus();
  await page.keyboard.press("Enter");

  await expect(page.locator("html")).toHaveAttribute("data-motion", "paused");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(stage).not.toHaveAttribute("data-hero-anim");
  await expect(page.locator("[data-tour]")).not.toHaveAttribute("data-auto", "on");

  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "paused");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(stage).not.toHaveAttribute("data-hero-anim");

  await toggle.click();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "running");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
});

test("loads paused under OS prefers-reduced-motion and allows explicit resume", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");

  const toggle = page.locator("[data-motion-toggle]");
  const stage = page.locator("[data-hero-stage]");

  await expect(page.locator("html")).toHaveAttribute("data-motion", "paused");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(stage).not.toHaveAttribute("data-hero-anim");

  await toggle.click();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "running");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");

  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "running");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
});
