import { test, expect, type Page } from "@playwright/test";
async function desktop(page: Page) {
  await page.addInitScript(() => {
    const calls: any[] = [];
    Object.assign(window, {
      isTauri: true,
      calls,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, data: any) => {
          calls.push({ cmd, data });
          if (cmd === "hardware")
            return {
              cpu: "Test CPU",
              threads: 8,
              ram: 8589934592,
              available: 4294967296,
              keys: [true, true],
            };
          if (cmd === "models") return ["local-example"];
          if (cmd === "windows")
            return [{ id: 2, pid: 3, app: "Notepad", title: "Intro" }];
          if (cmd === "begin") return 1;
          if (cmd === "plan") {
            if (data.prompt === "wait")
              await new Promise((resolve) =>
                Object.assign(window, { finish: resolve }),
              );
            if (data.guide) return { kind: "answer", text: "A local answer" };
            if (data.prompt.startsWith("Note "))
              return {
                kind: "note",
                name: "Introduction.txt",
                text: "Example",
              };
            return { kind: "launch", app: "Calculator" };
          }
          if (cmd === "approve") return "Action complete";
          return 1;
        },
      },
    });
  });
  await page.goto("/");
}
const approvals = (page: Page) =>
  page.evaluate(
    () => (window as any).calls.filter((x: any) => x.cmd === "approve").length,
  );
test("preview cannot send desktop actions", async ({ page }) => {
  await page.goto("/");
  await page.getByText("Create a note").click();
  await page.getByLabel("Task", { exact: true }).press("Enter");
  await expect(page.getByRole("alert")).toContainText("interface preview");
});
test("review, edit and approve only once, then clear sessions", async ({
  page,
}) => {
  await desktop(page);
  await page.getByText("Getting started").click();
  await page.getByText("Try a command").click();
  const input = page.getByLabel("Task", { exact: true });
  await input.press("Enter");
  await page.getByText("Edit", { exact: true }).click();
  await expect(input).toHaveValue("Open Calculator");
  await input.press("Enter");
  await expect(page.getByText("Review action")).toBeVisible();
  expect(await approvals(page)).toEqual(0);
  await page.getByText("Approve once").click();
  await expect(page.getByText("Action complete")).toBeVisible();
  expect(await approvals(page)).toEqual(1);
  await page.getByTitle("Sessions").click();
  await page.getByText("Clear history").click();
  await expect(page.getByText("No sessions yet")).toBeVisible();
});
test("stop invalidates late proposals", async ({ page }) => {
  await desktop(page);
  const input = page.getByLabel("Task", { exact: true });
  await input.fill("wait");
  await input.press("Enter");
  await page.waitForFunction(() => !!(window as any).finish);
  await page.getByText("Stop", { exact: true }).click();
  await page.evaluate(() => (window as any).finish());
  await expect(page.getByRole("alert")).toContainText("Stopped");
  await expect(page.getByText("Approve once")).toHaveCount(0);
  expect(await approvals(page)).toBe(0);
});
test("disabled permissions survive restart", async ({ page }) => {
  await desktop(page);
  await page.getByTitle("Permissions").click();
  await page.getByRole("switch", { name: "Launch app" }).click();
  await page.getByRole("switch", { name: "Read visible controls" }).click();
  await page.reload();
  await page.getByTitle("Attach window").click();
  await expect(page.getByRole("alert")).toContainText("window access");
  await page.getByText("Launch Calculator").click();
  await page.getByLabel("Submit task").click();
  await expect(page.getByRole("alert")).toContainText("disabled");
  expect(await approvals(page)).toBe(0);
});
test("image access requires explicit attachment and ends after guidance", async ({
  page,
}) => {
  await desktop(page);
  await page.getByTitle("Models").click();
  await page.getByText("local-example", { exact: false }).first().click();
  await page.getByTitle("Home", { exact: true }).click();
  await page.getByText("Guide", { exact: true }).click();
  await page.getByTitle("Attach window").click();
  await page.getByRole("switch").click();
  await page.getByText("Intro", { exact: true }).click();
  await page.getByLabel("Task", { exact: true }).fill("Explain the window");
  await page.getByLabel("Submit task").click();
  await expect(page.getByText("A local answer")).toBeVisible();
  const request = await page.evaluate(
    () => (window as any).calls.find((x: any) => x.cmd === "plan").data,
  );
  expect(request).toMatchObject({
    image: true,
    guide: true,
    model: "local-example",
    target: { id: 2 },
  });
  await page.getByText("New task").click();
  await expect(page.getByLabel("Detach window")).toHaveCount(0);
  await page.getByTitle("Attach window").click();
  await expect(page.getByRole("switch")).not.toBeChecked();
  expect(await approvals(page)).toBe(0);
});
test("theme and motion preferences, small window and compact review", async ({
  page,
}) => {
  await desktop(page);
  await page.setViewportSize({ width: 730, height: 565 });
  await page.getByTitle("Settings", { exact: true }).click();
  await page.getByText("Light", { exact: true }).click();
  await page.getByRole("switch").click();
  await page.reload();
  await expect(page.locator(".light.still")).toBeVisible();
  await page.getByText("Create a note").click();
  await page.getByTitle("Floating mode").click();
  await page.setViewportSize({ width: 380, height: 245 });
  await page.getByLabel("Submit task").click();
  await expect(page.getByText("Choose folder & save")).toBeVisible();
  expect(
    await page
      .locator(".scroll")
      .evaluate((e) => e.scrollWidth - e.clientWidth),
  ).toBe(0);
  await page.keyboard.press("Escape");
  await expect(page.getByRole("alert")).toContainText("Stopped");
});
