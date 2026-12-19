import AxeBuilder from "@axe-core/playwright";
import type { Page } from "playwright/test";
import { expect, test } from "./test-fixtures.js";

const WEB_ROUTES = ["/", "/projects", "/claude"] as const;
const WWW_ROUTES = [
  { route: "/", language: "en" },
  { route: "/zh/", language: "zh-CN" },
  { route: "/ja/", language: "ja" },
] as const;

const TOUR_TAB_IDS = ["tour-tab-overview", "tour-tab-projects", "tour-tab-replay"] as const;

async function expectNoLabelInNameViolations(page: Page, route: string) {
  const results = await new AxeBuilder({ page })
    .withRules(["label-content-name-mismatch"])
    .analyze();
  expect(
    results.violations,
    `label-content-name-mismatch violations on ${route}: ${JSON.stringify(results.violations, null, 2)}`,
  ).toEqual([]);
}

test("enforces WCAG 2.2 SC 2.5.3 label-content-name-mismatch across routes", async ({
  page,
}, testInfo) => {
  if (testInfo.project.name === "www-chromium") {
    for (const { route, language } of WWW_ROUTES) {
      await test.step(`www ${route} (${language})`, async () => {
        await page.goto(route);
        await expect(page.locator("html")).toHaveAttribute("lang", language);
        await expect(page.locator("#tour-tab-overview")).toBeVisible();

        await expectNoLabelInNameViolations(page, route);

        for (const tabId of TOUR_TAB_IDS) {
          const tab = page.locator(`#${tabId}`);
          await expect(tab).toBeVisible();
          const tabName = ((await tab.locator(".tab-name").textContent()) ?? "").trim();
          expect(tabName).not.toBe("");
          await expect(tab).toHaveAccessibleName(new RegExp(tabName));
        }
      });
    }
    return;
  }

  for (const route of WEB_ROUTES) {
    await test.step(`web ${route}`, async () => {
      await page.goto(route);
      await expect(page.locator("aside").getByRole("link", { name: /^CodeSesh/ })).toBeVisible();
      await expect(page.locator("main")).toBeVisible();
      await expectNoLabelInNameViolations(page, route);
    });
  }

  await test.step("sidebar brand link and preferences trigger start with visible text in en, zh-CN, and ja", async () => {
    await page.goto("/");
    const brandLink = page.locator("aside").getByRole("link", { name: /^CodeSesh/ });

    const locales = [
      {
        menuItem: "English",
        brandName: "CodeSesh overview",
        languageLabel: "English",
        preferencesSuffix: "Preferences",
      },
      {
        menuItem: "简体中文",
        brandName: "CodeSesh 概览",
        languageLabel: "简体中文",
        preferencesSuffix: "偏好设置",
      },
      {
        menuItem: "日本語",
        brandName: "CodeSesh の概要",
        languageLabel: "日本語",
        preferencesSuffix: "環境設定",
      },
    ] as const;

    for (const locale of locales) {
      const currentTrigger = page
        .locator("aside")
        .getByRole("button", { name: /· .+, (Preferences|偏好设置|環境設定)$/ });
      await currentTrigger.click();
      await page.getByRole("menuitemradio", { name: locale.menuItem, exact: true }).click();

      await expect(brandLink).toHaveAccessibleName(locale.brandName);
      expect(locale.brandName.startsWith("CodeSesh")).toBe(true);

      const trigger = page.locator("aside").getByRole("button", {
        name: new RegExp(`^${locale.languageLabel} · .+, ${locale.preferencesSuffix}$`),
      });
      await expect(trigger).toBeVisible();
      const visibleText = ((await trigger.locator("span").first().textContent()) ?? "").trim();
      await expect(trigger).toHaveAccessibleName(
        new RegExp(
          `^${visibleText.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\s*,\\s*${locale.preferencesSuffix}$`,
        ),
      );
    }
  });
});
