import { test, expect, type Page } from "@playwright/test";
async function desktop(page: Page) {
  await page.addInitScript(() => {
    const requests: any[] = [],
      modes: string[] = [],
      streams: MediaStream[] = [];
    const get = navigator.mediaDevices.getUserMedia.bind(
      navigator.mediaDevices,
    );
    navigator.mediaDevices.getUserMedia = async (options) => {
      const s = await get(options);
      streams.push(s);
      return s;
    };
    Object.assign(window, {
      isTauri: true,
      requests,
      modes,
      streams,
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, data: any) => {
          requests.push({ cmd, data });
          if (cmd === "position") modes.push(data.mode);
          if (cmd === "hardware")
            return { cpu: "Sample", ram: 8 * 1073741824, keys: [true, true] };
          if (cmd === "windows")
            return [{ app: "Notepad", title: "Document", id: 2, pid: 3 }];
          if (cmd === "begin") return 1;
          if (cmd === "pack_status") return [true, true, true];
          if (cmd === "stream_audio" && data.id && (window as any).stallStream)
            return new Promise((resolve) =>
              Object.assign(window, { lateStream: resolve }),
            );
          if (cmd === "transcribe" && (window as any).stallRecognition)
            return new Promise((resolve) =>
              Object.assign(window, { lateSpeech: resolve }),
            );
          if (cmd === "stream_audio" && data.id && (window as any).brokenWorker)
            throw "English speech engine stopped";
          if (cmd === "transcribe" && (window as any).brokenWorker)
            return {
              text: "minimize the window",
              review: false,
              conflict: false,
            };
          if (cmd === "stream_audio" && data.id && (window as any).negated) {
            return data.end
              ? { text: "open calculator", retry: false }
              : "do not open calculator";
          }
          if (cmd === "stream_audio" && data.id && (window as any).disagree) {
            return data.end
              ? { text: "minimize the window", retry: false }
              : "open you tube";
          }
          if (cmd === "stream_audio") {
            const retry = !!(window as any).unclear;
            const text = retry
              ? "open in star gram in brave"
              : "Open Calculator.";
            return data.end ? { text, retry } : text;
          }
          if (cmd === "transcribe" && (window as any).unclear)
            return {
              text: "open instagram in brave",
              review: false,
              conflict: false,
            };
          if (cmd === "transcribe")
            return {
              text: "Open Calculator.",
              review: !!(window as any).lowConfidence,
              conflict: !!(window as any).disagree,
            };
          if (cmd === "plan") {
            if (data.prompt === "Click File")
              throw "Several controls match. Which one did you mean?";
            if (data.prompt === "slow")
              await new Promise((r) => Object.assign(window, { finish: r }));
            if (data.guide)
              return { kind: "answer", text: "Look in the toolbar." };
            if (data.prompt === "show me the next section")
              return {
                kind: "window",
                op: "down",
                name: "Editor",
                instant: false,
              };
            if (data.prompt === "click View then click Zoom")
              return {
                kind: "click",
                label: "View",
                name: "Editor",
                text: "Step 1 of 2",
              };
            if (data.prompt === "minimize the window")
              return {
                kind: "window",
                op: "minimize",
                instant: true,
                name: "Editor",
              };
            if (!data.allow.launch) throw "Disabled in Permissions";
            if (data.prompt === "open instagram in brave")
              return {
                kind: "browser",
                app: "Brave",
                url: "https://www.instagram.com/",
                instant: true,
              };
            if (/open calculator/i.test(data.prompt))
              return { kind: "launch", app: "Calculator", instant: true };
            return {
              kind: "browse",
              url: "https://github.com/NittinChughani/Defri",
            };
          }
          if (
            cmd === "approve" &&
            data.step === 0 &&
            requests.some(
              (r) => r.data?.prompt === "click View then click Zoom",
            )
          )
            return {
              kind: "click",
              label: "Zoom",
              name: "Editor",
              step: 1,
              text: "Step 2 of 2",
            };
          if (cmd === "approve")
            return requests.some(
              (r) =>
                r.cmd === "plan" && r.data.prompt === "minimize the window",
            )
              ? "Window minimized"
              : "Opened Calculator.";
          if (cmd === "sample") return String(Date.now());
        },
      },
    });
  });
  await page.goto("/");
}
const button = (page: Page, name: string) =>
  page.getByRole("button", { name, exact: true });
const keyboard = async (page: Page) =>
  button(page, "Continue with keyboard only").click();
const count = (page: Page, cmd: string) =>
  page.evaluate(
    (c) => (window as any).requests.filter((r: any) => r.cmd === c).length,
    cmd,
  );
test("permission first, separate preferences and top dock on relaunch", async ({
  page,
}) => {
  await desktop(page);
  await expect(button(page, "Start Defri")).toBeDisabled();
  await button(page, "Settings").click();
  await button(page, "Display").click();
  await button(page, "Dark").click();
  await page.getByRole("switch", { name: "Motion" }).click();
  await button(page, "Done").click();
  await keyboard(page);
  await expect(page.locator(".light.still.bar")).toBeVisible();
  await expect(page.getByRole("textbox")).toHaveCount(0);
  await page.reload();
  await expect(button(page, "Keyboard")).toBeVisible();
  expect(await page.evaluate(() => (window as any).streams.length)).toBe(0);
  await expect
    .poll(() => page.evaluate(() => (window as any).modes))
    .toEqual(["bar"]);
});
test("real Web Audio capture with synthetic mic releases on pause and proposes a single action", async ({
  page,
}) => {
  await desktop(page);
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect(button(page, "Finish speaking")).toBeVisible();
  await expect.poll(() => count(page, "approve")).toBe(1);
  await expect(button(page, "Approve once")).toHaveCount(0);
  expect(
    await page.evaluate(() =>
      (window as any).streams.every((s: MediaStream) => !s.active),
    ),
  ).toBe(true);
  expect(await count(page, "transcribe")).toBe(1);
  const blocks = await page.evaluate(() =>
    (window as any).requests
      .filter((r: any) => r.cmd === "stream_audio" && r.data.id !== null)
      .map((r: any) => ({ end: r.data.end, bytes: atob(r.data.audio).length })),
  );
  expect(blocks.length).toBeGreaterThan(2);
  // Both bursts on either side of the 450 ms pause must reach the final reader.
  const complete = await page.evaluate(
    () =>
      atob(
        (window as any).requests.find((r: any) => r.cmd === "transcribe").data
          .audio,
      ).length,
  );
  expect(complete).toBeGreaterThan(32000);
  expect(blocks.reduce((total: number, b: any) => total + b.bytes, 0)).toBe(
    complete,
  );
  expect(
    blocks
      .slice(0, -1)
      .every((b: any) => !b.end && b.bytes > 0 && b.bytes <= 4096),
  ).toBe(true);
  expect(blocks.at(-1)).toEqual({ end: true, bytes: 0 });
  await expect(button(page, "Keyboard")).toBeVisible();
  expect(await count(page, "approve")).toBe(1);
});
test("editing and stopping a delayed proposal never runs it", async ({
  page,
}) => {
  await desktop(page);
  await keyboard(page);
  await button(page, "Assistant menu").click();
  await button(page, "Visit a website").click();
  await button(page, "Submit task").click();
  await button(page, "Edit").click();
  await page.getByLabel("Task", { exact: true }).fill("slow");
  await button(page, "Submit task").click();
  await page.waitForFunction(() => !!(window as any).finish);
  await page.keyboard.press("Escape");
  await page.evaluate(() => (window as any).finish());
  await expect(button(page, "Keyboard")).toBeVisible();
  expect(await count(page, "approve")).toBe(0);
});
test("attached snapshots expire and guide mode cannot execute", async ({
  page,
}) => {
  await desktop(page);
  await page.getByRole("switch", { name: "Window access" }).click();
  await keyboard(page);
  await button(page, "Attach window").click();
  await page.getByRole("switch", { name: "Include a snapshot" }).click();
  await page.getByLabel("Image area").selectOption("left");
  await page.getByText("Document", { exact: true }).click();
  await button(page, "Keyboard").click();
  await button(page, "Guide").click();
  await page.getByLabel("Task", { exact: true }).fill("Help");
  await button(page, "Submit task").click();
  await expect(page.getByText("Look in the toolbar.")).toBeVisible();
  expect(
    await page.evaluate(
      () => (window as any).requests.find((r: any) => r.cmd === "plan").data,
    ),
  ).toMatchObject({
    guide: true,
    image: true,
    area: "left",
    target: { id: 2 },
  });
  await button(page, "Done").click();
  await expect(button(page, "Attach window")).toBeVisible();
  expect(await count(page, "approve")).toBe(0);
});
test("screen change tracking needs permission and can be detached", async ({
  page,
}) => {
  await desktop(page);
  await keyboard(page);
  await button(page, "Attach window").click();
  await expect(page.getByRole("alert")).toBeVisible();
  await page.getByRole("switch", { name: "Window access" }).click();
  await button(page, "Done").click();
  await button(page, "Attach window").click();
  await page.getByRole("switch", { name: "Watch for changes" }).click();
  await page.getByText("Document", { exact: true }).click();
  await expect.poll(() => count(page, "sample")).toBeGreaterThan(1);
  await button(page, "Detach window").click();
  await expect(button(page, "Attach window")).toBeVisible();
});
test("no access after denied microphone and shortcut alternative works", async ({
  page,
}) => {
  await desktop(page);
  await page.evaluate(() => {
    navigator.mediaDevices.getUserMedia = async () => {
      throw Error("Denied");
    };
  });
  await button(page, "Allow").click();
  await expect(page.getByRole("alert")).toBeVisible();
  await expect(button(page, "Start Defri")).toBeDisabled();
  await keyboard(page);
  await page.keyboard.press("Control+k");
  await expect(page.getByLabel("Task", { exact: true })).toBeFocused();
  expect(await count(page, "transcribe")).toBe(0);
});
test("manual permissions persist and limit new requests", async ({ page }) => {
  await desktop(page);
  await keyboard(page);
  await button(page, "Settings").click();
  await button(page, "Access").click();
  await page.getByText("Individual permissions").click();
  await page.getByRole("switch", { name: "Launch app" }).click();
  await page.reload();
  await button(page, "Keyboard").click();
  await page.getByLabel("Task", { exact: true }).fill("Open Calculator");
  await button(page, "Submit task").click();
  await expect(page.getByRole("alert")).toContainText("Disabled");
  expect(await count(page, "approve")).toBe(0);
});
test("hands-free releases the microphone, speaks, rearms and stops on Escape", async ({
  page,
}) => {
  await desktop(page);
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Assistant menu").click();
  await button(page, "Guide only").click();
  await button(page, "Hands-free").click();
  await expect
    .poll(() => count(page, "stream_audio"), { timeout: 11000 })
    .toBeGreaterThan(0);
  await expect(
    page.getByText("Open Calculator.", { exact: true }),
  ).toBeVisible();
  await expect.poll(() => count(page, "speech")).toBe(1);
  await expect(page.getByText("Listening", { exact: true })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(button(page, "Keyboard")).toBeVisible();
  await expect
    .poll(() =>
      page.evaluate(() =>
        (window as any).streams.every((s: MediaStream) => !s.active),
      ),
    )
    .toBe(true);
  expect(await count(page, "approve")).toBe(0);
});
test("detaching during review invalidates the proposal", async ({ page }) => {
  await desktop(page);
  await page.getByRole("switch", { name: "Window access" }).click();
  await keyboard(page);
  await button(page, "Attach window").click();
  await page.getByText("Document", { exact: true }).click();
  await button(page, "Keyboard").click();
  await page.getByLabel("Task", { exact: true }).fill("Click Back");
  await button(page, "Submit task").click();
  await expect(button(page, "Approve once")).toBeVisible();
  await page.locator(".connected").click();
  await expect(button(page, "Approve once")).toHaveCount(0);
  expect(await count(page, "approve")).toBe(0);
});

test("a window command runs once and collapses back to the bar", async ({
  page,
}) => {
  await desktop(page);
  await page.getByRole("switch", { name: "Window access" }).click();
  await keyboard(page);
  await button(page, "Keyboard").click();
  await page.getByLabel("Task", { exact: true }).fill("minimize the window");
  await button(page, "Submit task").click();
  await expect(page.getByRole("status")).toContainText("Window minimized");
  await expect(button(page, "Keyboard")).toBeVisible();
  expect(await count(page, "approve")).toBe(1);
  expect(await count(page, "speech")).toBe(0);
});

async function typeRequest(page: Page, request: string) {
  await button(page, "Keyboard").click();
  await page.getByLabel("Task", { exact: true }).fill(request);
  await button(page, "Submit task").click();
}
test("leaving Guide only never executes a request or grants access", async ({
  page,
}) => {
  await desktop(page);
  await keyboard(page);
  await button(page, "Assistant menu").click();
  await button(page, "Guide only").click();
  await button(page, "Close").click();
  await typeRequest(page, "turn off guide mode");
  await expect(button(page, "Keyboard")).toBeVisible();
  expect(
    await page.evaluate(() => JSON.parse(localStorage.defri2)),
  ).toMatchObject({ guide: false, window: false });
  expect(await count(page, "plan")).toBe(0);
  expect(await count(page, "approve")).toBe(0);
});
test("model window proposals always wait for approval and default to animated travel", async ({
  page,
}) => {
  await desktop(page);
  await page.getByRole("switch", { name: "Window access" }).click();
  await keyboard(page);
  await typeRequest(page, "show me the next section");
  await expect(button(page, "Approve once")).toBeVisible();
  expect(await count(page, "approve")).toBe(0);
  await button(page, "Approve once").click();
  await expect.poll(() => count(page, "approve")).toBe(1);
  expect(
    await page.evaluate(
      () =>
        (window as any).requests.find((r: any) => r.cmd === "approve").data
          .speed,
    ),
  ).toBe(100);
});
test("a fresh review is needed for the next observed control", async ({
  page,
}) => {
  await desktop(page);
  await page.getByRole("switch", { name: "Window access" }).click();
  await keyboard(page);
  await typeRequest(page, "click View then click Zoom");
  await expect(page.locator(".detail")).toContainText("View");
  await button(page, "Approve once").click();
  await expect(page.locator(".detail")).toContainText("Zoom");
  expect(await count(page, "approve")).toBe(1);
  await button(page, "Approve once").click();
  await expect.poll(() => count(page, "approve")).toBe(2);
  expect(
    await page.evaluate(() =>
      (window as any).requests
        .filter((r: any) => r.cmd === "approve")
        .map((r: any) => r.data.step),
    ),
  ).toEqual([0, 1]);
});

test("a failed English worker retries locally once and recovered actions require review", async ({
  page,
}) => {
  await desktop(page);
  await page.evaluate(() => {
    (window as any).brokenWorker = true;
  });
  await page.getByRole("switch", { name: "Window access" }).click();
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect(button(page, "Approve once")).toBeVisible();
  expect(await count(page, "transcribe")).toBe(1);
  expect(await count(page, "approve")).toBe(0);
  expect(
    await page.evaluate(
      () =>
        atob(
          (window as any).requests.find((r: any) => r.cmd === "transcribe").data
            .audio,
        ).length,
    ),
  ).toBeGreaterThan(6400);
});

test("an unclear launch retries the same audio and opens the resolved site without window access", async ({
  page,
}) => {
  await desktop(page);
  await page.evaluate(() => {
    (window as any).unclear = true;
  });
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect.poll(() => count(page, "approve")).toBe(1);
  const turns = await page.evaluate(() =>
    (window as any).requests.filter((r: any) =>
      ["plan", "transcribe"].includes(r.cmd),
    ),
  );
  expect(turns.map((r: any) => r.cmd)).toEqual(["transcribe", "plan"]);
  expect(turns[0].data.first).toBe("open in star gram in brave");
  expect(turns[1].data).toMatchObject({
    prompt: "open instagram in brave",
    target: null,
    allow: { window: false },
  });
  await expect(button(page, "Approve once")).toHaveCount(0);
});
test("full setup hides download management and respects manual review", async ({
  page,
}) => {
  await desktop(page);
  await keyboard(page);
  await button(page, "Settings").click();
  await expect(button(page, "Downloads")).toHaveCount(0);
  await button(page, "Access").click();
  await page.getByRole("switch", { name: "Instant actions" }).click();
  await button(page, "Done").click();
  await typeRequest(page, "open instagram in brave");
  await expect(page.locator(".detail")).toContainText("Brave");
  await expect(button(page, "Approve once")).toBeVisible();
  expect(await count(page, "approve")).toBe(0);
});

test("a stalled decoder releases the mic, retries once and ignores late captions", async ({
  page,
}) => {
  await desktop(page);
  await page.evaluate(() => {
    Object.assign(window, { stallStream: true, brokenWorker: true });
  });
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect(button(page, "Approve once")).toBeVisible({ timeout: 10000 });
  await page.evaluate(() => (window as any).lateStream("open calculator"));
  expect(await count(page, "transcribe")).toBe(1);
  expect(await count(page, "plan")).toBe(1);
  expect(await count(page, "approve")).toBe(0);
  expect(
    await page.evaluate(() =>
      (window as any).streams.every((s: MediaStream) => !s.active),
    ),
  ).toBe(true);
});
test("expired recognition keeps the caption and a fresh turn can run exactly once", async ({
  page,
}) => {
  test.setTimeout(45000);
  await desktop(page);
  await page.evaluate(() => {
    Object.assign(window, { unclear: true, stallRecognition: true });
  });
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect(page.getByRole("alert")).toContainText("too long", {
    timeout: 25000,
  });
  await expect(page.getByText(/Heard.*star gram/)).toBeVisible();
  expect(await count(page, "plan")).toBe(0);
  await page.evaluate(() => {
    Object.assign(window, { unclear: false, stallRecognition: false });
  });
  await button(page, "Retry").click();
  await page.evaluate(() => (window as any).lateSpeech("minimize the window"));
  await expect.poll(() => count(page, "approve")).toBe(1);
  expect(await count(page, "plan")).toBe(1);
  expect(
    await page.evaluate(
      () =>
        (window as any).requests.find((r: any) => r.cmd === "plan").data.prompt,
    ),
  ).toBe("Open Calculator.");
});
test("stopping during final recognition invalidates the result", async ({
  page,
}) => {
  await desktop(page);
  await page.evaluate(() => {
    Object.assign(window, { unclear: true, stallRecognition: true });
  });
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await page.waitForFunction(() => !!(window as any).lateSpeech);
  await button(page, "Stop").click();
  await page.evaluate(() => (window as any).lateSpeech("minimize the window"));
  await expect(button(page, "Talk to Defri")).toBeVisible();
  expect(await count(page, "plan")).toBe(0);
  expect(await count(page, "approve")).toBe(0);
});

test("conflicting launch and final captions cannot move a window", async ({
  page,
}) => {
  await desktop(page);
  await page.evaluate(() => {
    (window as any).disagree = true;
  });
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect(page.getByRole("alert")).toContainText("different action");
  expect(await count(page, "plan")).toBe(0);
  expect(await count(page, "approve")).toBe(0);
});
test("preview never dispatches even an instant plan", async ({ page }) => {
  await desktop(page);
  await keyboard(page);
  await button(page, "Settings").click();
  await button(page, "Access").click();
  await page.getByText("Individual permissions").click();
  await page.getByRole("switch", { name: "Preview only" }).click();
  await button(page, "Done").click();
  await typeRequest(page, "open calculator");
  await expect(page.locator(".detail")).toContainText("Preview only");
  await expect(button(page, "Approve once")).toHaveCount(0);
  expect(await count(page, "approve")).toBe(0);
});
test("queued literal text survives editing, composition and Shift+Enter", async ({
  page,
}) => {
  await desktop(page);
  await keyboard(page);
  await button(page, "Keyboard").click();
  const field = page.getByLabel("Task", { exact: true });
  await field.fill("type example");
  await field.press("Shift+Enter");
  await field.dispatchEvent("keydown", { key: "Enter", isComposing: true });
  expect(await count(page, "plan")).toBe(0);
  const phrase = "Open Notepad and type   Hello 😊\nسلام  ";
  await field.fill(phrase);
  await button(page, "Queue task").click();
  expect(await count(page, "plan")).toBe(0);
  await page.getByText("Queued", { exact: true }).first().click();
  await expect(field).toHaveValue(phrase);
  await button(page, "Submit task").click();
  await expect.poll(() => count(page, "plan")).toBe(1);
  expect(
    await page.evaluate(
      () =>
        (window as any).requests.find((r: any) => r.cmd === "plan").data.prompt,
    ),
  ).toBe(phrase);
});
test("pause invalidates a pending response and resume goes back to editing", async ({
  page,
}) => {
  await desktop(page);
  await keyboard(page);
  await typeRequest(page, "slow");
  await page.waitForFunction(() => !!(window as any).finish);
  await button(page, "Pause task").click();
  await page.evaluate(() => (window as any).finish());
  await button(page, "Assistant menu").click();
  await button(page, "Recent activity").click();
  await page
    .getByText(/Paused · Check prior/)
    .first()
    .click();
  await expect(page.getByLabel("Task", { exact: true })).toHaveValue("slow");
  expect(await count(page, "approve")).toBe(0);
});
test("microphone loss ends the turn without transcription or execution", async ({
  page,
}) => {
  await desktop(page);
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await page.waitForFunction(
    () => !!(window as any).streams[1]?.getAudioTracks()[0].onended,
  );
  await page.evaluate(() =>
    (window as any).streams[1]
      .getAudioTracks()[0]
      .dispatchEvent(new Event("ended")),
  );
  await expect(page.getByRole("alert")).toContainText("disconnected");
  expect(await count(page, "approve")).toBe(0);
  expect(await count(page, "plan")).toBe(0);
  expect(await count(page, "transcribe")).toBe(0);
});

test("a lost negation cannot turn into an instant launch", async ({ page }) => {
  await desktop(page);
  await page.evaluate(() => {
    (window as any).negated = true;
  });
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect(page.getByText("Please clarify", { exact: true })).toBeVisible();
  expect(await count(page, "plan")).toBe(0);
  expect(await count(page, "approve")).toBe(0);
});
test("clarification keeps the original attachment and asks for a fresh review", async ({
  page,
}) => {
  await desktop(page);
  await page.getByRole("switch", { name: "Window access" }).click();
  await keyboard(page);
  await button(page, "Attach window").click();
  await page.getByText("Document", { exact: true }).click();
  await typeRequest(page, "Click File");
  await expect(page.getByText("Please clarify", { exact: true })).toBeVisible();
  await button(page, "Edit request").click();
  const task = page.getByLabel("Task", { exact: true });
  await expect(task).toHaveValue("Click File");
  await task.fill("Click Back");
  await button(page, "Submit task").click();
  await expect(button(page, "Approve once")).toBeVisible();
  const last = await page.evaluate(
    () =>
      (window as any).requests.filter((r: any) => r.cmd === "plan").at(-1).data,
  );
  expect(last.target).toMatchObject({ id: 2, pid: 3 });
  expect(last.image).toBe(false);
  expect(await count(page, "approve")).toBe(0);
});

test("a low-confidence final reading cannot use instant actions", async ({
  page,
}) => {
  await desktop(page);
  await page.evaluate(() => {
    (window as any).lowConfidence = true;
  });
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect(button(page, "Approve once")).toBeVisible({ timeout: 9000 });
  expect(await count(page, "transcribe")).toBe(1);
  expect(await count(page, "approve")).toBe(0);
});
test("calibration can recognize a command without planning or running it", async ({
  page,
}) => {
  await desktop(page);
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Settings").click();
  await button(page, "Calibrate").click();
  await expect(page.getByRole("status")).toContainText("Open Calculator.", {
    timeout: 12000,
  });
  expect(await count(page, "plan")).toBe(0);
  expect(await count(page, "approve")).toBe(0);
  expect(
    await page.evaluate(() =>
      (window as any).streams.every((s: MediaStream) => !s.active),
    ),
  ).toBe(true);
});
test("leaving calibration stops capture and discards the sample", async ({
  page,
}) => {
  await desktop(page);
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Settings").click();
  await button(page, "Calibrate").click();
  await expect(page.getByRole("status")).toContainText(/Stay quiet|Speak now/);
  await button(page, "Access").click();
  await expect
    .poll(() =>
      page.evaluate(() =>
        (window as any).streams.every((s: MediaStream) => !s.active),
      ),
    )
    .toBe(true);
  expect(await count(page, "transcribe")).toBe(0);
  expect(await count(page, "plan")).toBe(0);
});

test("muting mid-sentence discards the entire turn", async ({ page }) => {
  await desktop(page);
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await expect(page.getByText("Listening", { exact: true })).toBeVisible();
  await page.evaluate(() =>
    (window as any).streams[1]
      .getAudioTracks()[0]
      .dispatchEvent(new Event("mute")),
  );
  await expect(page.getByRole("alert")).toContainText("muted");
  expect(await count(page, "transcribe")).toBe(0);
  expect(await count(page, "plan")).toBe(0);
});
test("manual finish flushes the final samples once", async ({ page }) => {
  await desktop(page);
  await button(page, "Allow").click();
  await button(page, "Start Defri").click();
  await button(page, "Talk to Defri").click();
  await page.waitForFunction(
    () =>
      (window as any).requests.filter(
        (r: any) => r.cmd === "stream_audio" && r.data.id,
      ).length >= 5,
  );
  await button(page, "Finish speaking").click();
  await expect.poll(() => count(page, "transcribe")).toBe(1);
  const sizes = await page.evaluate(() => {
    const reqs = (window as any).requests;
    return [
      atob(reqs.find((r: any) => r.cmd === "transcribe").data.audio).length,
      reqs
        .filter((r: any) => r.cmd === "stream_audio" && r.data.id)
        .reduce((n: number, r: any) => n + atob(r.data.audio).length, 0),
    ];
  });
  expect(sizes[0]).toBe(sizes[1]);
  expect(await count(page, "approve")).toBe(1);
});
