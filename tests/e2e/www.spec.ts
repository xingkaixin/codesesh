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

const motionLocaleCopy = [
  {
    route: "/",
    running: "Animations: Playing. Pause.",
    paused: "Animations: Paused. Resume.",
  },
  {
    route: "/zh/",
    running: "动画: 播放中，点击暂停",
    paused: "动画: 已暂停，点击恢复",
  },
  {
    route: "/ja/",
    running: "アニメーション: 再生中。クリックして一時停止します。",
    paused: "アニメーション: 一時停止中。クリックして再開します。",
  },
] as const;

for (const item of motionLocaleCopy) {
  test(`motion toggle exposes localized accessible status on ${item.route}`, async ({ page }) => {
    await page.goto(item.route);

    const toggle = page.locator("[data-motion-toggle]");
    await expect(toggle).toHaveAttribute("aria-pressed", "false");
    await expect(toggle.locator("[data-motion-status]")).toHaveText(item.running);

    await toggle.focus();
    await page.keyboard.press("Enter");

    await expect(page.locator("html")).toHaveAttribute("data-motion", "paused");
    await expect(toggle).toHaveAttribute("aria-pressed", "true");
    await expect(toggle.locator("[data-motion-status]")).toHaveText(item.paused);
  });
}

test("motion toggle pauses animations, persists across reloads, and resumes cleanly", async ({
  page,
}) => {
  await page.goto("/");

  const toggle = page.locator("[data-motion-toggle]");
  const stage = page.locator("[data-hero-stage]");

  await expect(page.locator("html")).not.toHaveAttribute("data-motion", "paused");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");

  // Pause motion via header toggle
  await toggle.click();

  await expect(page.locator("html")).toHaveAttribute("data-motion", "paused");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(stage).not.toHaveAttribute("data-hero-anim");

  // All infinite CSS animations are disabled and feature cards remain legible (not opacity: 0)
  const pausedState = await page.evaluate(() => {
    const selectors = [
      ".vs-bar i",
      ".vs-live",
      ".vt-sub",
      ".pop",
      ".alias",
      ".vq-r",
      ".lk .up",
      ".prog i",
      ".pk",
      ".live",
      ".mm .scrub",
    ];
    const animNames = selectors.map((sel) => {
      const el = document.querySelector(sel);
      return el ? getComputedStyle(el).animationName : null;
    });
    const featureOpacities = [".vs-live", ".vt-sub", ".pop", ".alias"].map((sel) => {
      const el = document.querySelector(sel);
      return el ? Number(getComputedStyle(el).opacity) : null;
    });
    return {
      animNames,
      featureOpacities,
      stored: window.localStorage.getItem("www-motion"),
    };
  });

  expect(pausedState.stored).toBe("paused");
  for (const name of pausedState.animNames) {
    if (name !== null) expect(name).toBe("none");
  }
  for (const opacity of pausedState.featureOpacities) {
    expect(opacity).toBe(1);
  }

  // Reloading preserves paused state before first paint and never sets data-hero-anim
  await page.reload();
  await expect(page.locator("html")).toHaveAttribute("data-motion", "paused");
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  await expect(stage).not.toHaveAttribute("data-hero-anim");

  // Activating a second time after loading paused resumes CSS animations and hero stage
  await toggle.click();
  await expect(page.locator("html")).not.toHaveAttribute("data-motion", "paused");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");

  const resumedState = await page.evaluate(() => {
    const el = document.querySelector(".vs-live");
    return {
      stored: window.localStorage.getItem("www-motion"),
      animName: el ? getComputedStyle(el).animationName : null,
    };
  });
  expect(resumedState.stored).toBe("running");
  expect(resumedState.animName).not.toBe("none");
});

test("loads paused when OS prefers-reduced-motion is enabled and no preference is saved", async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");

  await expect(page.locator("html")).toHaveAttribute("data-motion", "paused");
  await expect(page.locator("[data-motion-toggle]")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("[data-hero-stage]")).not.toHaveAttribute("data-hero-anim");
});

for (const width of [320, 390, 1280]) {
  test(`header motion toggle fits without horizontal overflow at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 });
    await page.goto("/");

    const toggle = page.locator("[data-motion-toggle]");
    await expect(toggle).toBeVisible();

    const overflow = await page.evaluate(
      () => document.documentElement.scrollWidth - window.innerWidth,
    );
    expect(overflow).toBeLessThanOrEqual(0);
  });
}
