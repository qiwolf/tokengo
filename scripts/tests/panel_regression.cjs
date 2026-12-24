// Node 20+, Playwright with Chromium. Run against a local build:
// node scripts/tests/panel_regression.cjs target/release/tokengo-server crates/web/dist
// Each scenario starts an isolated server. Never point this test at an existing DB.
const assert = require("node:assert/strict");
const { chromium } = require("playwright");
const { spawn } = require("node:child_process");
const fs = require("node:fs/promises");
const os = require("node:os");
const path = require("node:path");
const net = require("node:net");
const { once } = require("node:events");
const { randomUUID } = require("node:crypto");
const { setTimeout: delay } = require("node:timers/promises");

async function withServer(binary, web, run) {
  const listener = net.createServer().listen(0, "127.0.0.1");
  await once(listener, "listening");
  const addr = "127.0.0.1:" + listener.address().port;
  await new Promise((resolve) => listener.close(resolve));
  const base = "http://" + addr;
  const dir = await fs.mkdtemp(path.join(os.tmpdir(), "tokengo-ui-"));
  const child = spawn(binary, [], {
    cwd: dir,
    env: {
      TOKENGO_DB: path.join(dir, "db"),
      TOKENGO_MASTER_KEY_FILE: path.join(dir, "key"),
      TOKENGO_LISTEN: addr,
      TOKENGO_WEB_DIR: web,
    },
    stdio: ["ignore", "ignore", "inherit"],
  });
  const exited = once(child, "close");
  try {
    for (let n = 0; n < 100; n++) {
      if (child.exitCode !== null) break;
      const ready = await fetch(base + "/readyz", { signal: AbortSignal.timeout(500) }).catch(() => null);
      if (ready?.ok) {
        await run(base);
        return;
      }
      await delay(100);
    }
    throw Error("isolated server failed to start");
  } finally {
    child.kill();
    await exited;
    await fs.rm(dir, { recursive: true, force: true });
  }
}

async function main() {
  const [binary, web] = process.argv.slice(2).map((p) => path.resolve(p));
  assert(binary && web, "expected server executable and web dist directory");
  await fs.access(binary, fs.constants.X_OK);
  await fs.access(path.join(web, "index.html"));
  const browser = await chromium.launch({ executablePath: process.env.CHROMIUM_PATH });
  try {
    for (const scenario of [
      routingAndLayout,
      modelToggle,
      usageRetry,
      channelDrafts,
      sourceParameters,
      priceAndKeyScopes,
      priceTable,
    ]) {
      await withServer(binary, web, async (base) => {
        const p = await browser.newPage({ timezoneId: "UTC", viewport: { width: 1440, height: 900 } });
        p.setDefaultTimeout(8000);
        const errors = [];
        p.on("pageerror", (e) => errors.push(e.message));
        const api = async (method, endpoint, data) => {
          const r = await p.request.fetch(base + "/api/" + endpoint, {
            method,
            headers: { "x-tokengo-panel": "1" },
            data,
          });
          assert(r.ok(), endpoint + " " + r.status());
          return r.json();
        };
        try {
          await api("POST", "account/setup", { password: "Test-" + randomUUID() });
          await scenario(p, base, api);
          assert.deepEqual(errors, []);
          console.log("PASS", scenario.name);
        } finally {
          await p.context().close();
        }
      });
    }
  } finally {
    await browser.close();
  }
}

async function routingAndLayout(p, base, api) {
  await api("PUT", "auto-policy", { strategy: "sequence", explore: true });
  console.log("before", await api("GET", "auto-policy"));
  let first = true,
    hold = true;
  const paths = [];
  p.on("request", (r) => {
    let u = new URL(r.url());
    if (u.pathname.startsWith("/api")) paths.push(r.method() + " " + u.pathname);
  });
  await p.route("**/api/auto-policy", async (r) => {
    if (first && r.request().method() === "GET") {
      first = false;
      await new Promise((s) => setTimeout(s, 1700));
    }
    if (!p.isClosed()) await r.continue();
  });
  await p.route("**/api/model-routes", async (r) => {
    while (hold && !p.isClosed()) await new Promise((s) => setTimeout(s, 50));
    if (!p.isClosed()) await r.continue();
  });
  await p.goto(base + "/ui/#models");
  const btn = (name) => p.getByRole("button", { name, exact: true }).first();
  await btn("自动选择与路由策略").click();
  assert(await btn("速度优先").isDisabled());
  await p.waitForFunction(() =>
    [...document.querySelectorAll("button")].some((b) => b.innerText === "速度优先" && !b.disabled),
  );
  assert(await p.locator("dialog[open] input[type=checkbox]").first().isChecked());
  assert.equal(paths.filter((x) => x === "GET /api/model-routes").length, 1);
  console.log(
    "initial requests",
    paths,
    "checked",
    await p.locator("dialog[open] input[type=checkbox]").first().isChecked(),
  );
  await Promise.all([
    p.waitForResponse((r) => r.url().endsWith("/api/auto-policy") && r.request().method() === "PUT"),
    btn("速度优先").click(),
  ]);
  await p.waitForTimeout(300);
  console.log("after", await api("GET", "auto-policy"));
  assert.deepEqual((await api("GET", "auto-policy")).policy, { explore: true, strategy: "fastest" });
  hold = false;
  await p.waitForTimeout(700);
  await p.keyboard.press("Escape");
  await p.waitForTimeout(300);
  await p.goto(base + "/ui/#overview");
  await p.waitForTimeout(350);
  hold = true;
  await p.goto(base + "/ui/#models");
  await btn("模型路由与回退约束").click();
  await p.waitForTimeout(300);
  console.log(
    "slow modal disabled",
    await p.locator("dialog[open]").getByText("关闭", { exact: true }).first().isDisabled(),
  );
  await p.keyboard.press("Escape");
  await p.waitForTimeout(200);
  console.log("open after Esc", await p.locator("dialog[open]").count());
  assert.equal(await p.locator("dialog[open]").count(), 0);
  hold = false;
  await p.waitForTimeout(650);
  await p.keyboard.press("Escape");
  for (const w of [1440, 390, 320]) {
    await p.setViewportSize({ width: w, height: 844 });
    for (const page of [
      "overview",
      "channels",
      "models",
      "shared-models",
      "services",
      "probes",
      "users",
      "billing",
      "settings",
      "account",
    ]) {
      await p.goto(base + "/ui/#" + page);
      await p.waitForTimeout(250);
      console.log(
        w,
        page,
        await p.evaluate(() => ({
          docWidth: document.documentElement.scrollWidth,
          title: document.title.split(" ·")[0],
          clipped: Array.from(document.querySelectorAll("button,select"))
            .filter(
              (e) =>
                e.clientWidth && e.scrollWidth > e.clientWidth + 3 && e.getBoundingClientRect().width > 0,
            )
            .map((e) => [e.innerText.slice(0, 18), e.scrollWidth - e.clientWidth])
            .slice(0, 5),
        })),
      );
      assert((await p.evaluate(() => document.documentElement.scrollWidth)) <= w);
      if (page === "users")
        assert(
          await p
            .locator(".users-directory-footer button")
            .evaluate((e) => e.getBoundingClientRect().height < 56),
        );
      if (page === "overview" && w === 1440) {
        await btn("调用异常").click();
        assert.equal(await p.getByText("模型冷却", { exact: true }).count(), 0);
      }
    }
  }
}

async function modelToggle(p, base, api) {
  await api("POST", "channels", {
    name: "sample",
    base_url: "http://127.0.0.1:43973/v1",
    models: [{ model: "review-chat", upstream: "review-chat" }],
  });
  await api("PUT", "models/review-chat/kind", { kind: "chat" });
  let calls = [];
  p.on("request", (r) => {
    if (r.url().includes("/api/model-")) calls.push([r.method(), r.url().split("/api/")[1], r.postData()]);
  });
  await p.goto(base + "/ui/#models");
  await p.locator(".model-parameter-trigger").first().click();
  await p.waitForTimeout(400);
  console.log("initial", calls);
  calls = [];
  await p.locator(".model-toggle").first().click();
  await p.waitForTimeout(500);
  await p.getByRole("button", { name: "刷新", exact: true }).first().click();
  await p.waitForTimeout(400);
  console.log("after switch and refresh", calls, await p.locator(".model-toggle").allTextContents());
  assert.equal(await p.locator(".model-toggle").count(), 0);
  assert.equal(calls.filter((x) => x[0] === "PUT").length, 1);
  assert.equal((await api("GET", "model-routes")).models[0].enabled, false);
}

async function usageRetry(p, base) {
  const account = {
    id: 2,
    username: "user",
    display_name: "test",
    role: "user",
    user_id: 2,
    enabled: true,
    created_at_ms: 1,
  };
  await p.route("**/api/account/me", (r) => r.fulfill({ json: { account } }));
  const summary = {
    request_count: 1,
    ledger_count: 1,
    input_tokens: 1,
    output_tokens: 1,
    total_tokens: 2,
    unknown_input_entries: 0,
    unknown_output_entries: 0,
    unpriced_entries: 0,
  };
  let stats = 0;
  await p.route("**/api/account/usage/analytics?*", (r) => {
    stats++;
    return r.fulfill({ json: { summary, analytics: {} } });
  });
  let fail = true,
    retryUrl;
  await p.route("**/api/account/portal?*", (r) => {
    const u = new URL(r.request().url());
    console.log("portal", u.search);
    let today = u.searchParams.get("start_at") !== "1767225600";
    if (!today) retryUrl = u.search;
    if (!today && fail) {
      fail = false;
      return r.fulfill({ status: 503, json: { error: { message: "synthetic refresh error" } } });
    }
    const entries = Array.from({ length: today ? 25 : 1 }, (_, i) => ({
      id: today ? 100 - i : 11,
      request_id: 1,
      key_id: 1,
      model: today ? "TODAY-A" : "OLDER-B",
      billing_unit: "token",
      status: "settled",
      usage_certainty: "exact",
      created_ms: today ? Date.now() : 1767225600100,
    }));
    return r.fulfill({
      json: { account, keys: [], usage: { summary, entries, next_before_id: today ? 76 : null } },
    });
  });
  await p.goto(base + "/ui/?case=2#portal");
  await p.getByText("TODAY-A", { exact: true }).first().waitFor();
  await p.waitForTimeout(300);
  await p.getByText("查询", { exact: true }).first().click();
  await p.waitForTimeout(400);
  console.log("analytics calls after two identical searches", stats);
  assert.equal(stats, 2);
  await p.locator("#usage-period").selectOption("custom");
  await p.locator("#usage-start").fill("2026-01-01");
  await p.locator("#usage-end").fill("2026-01-01");
  await p.getByText("查询", { exact: true }).first().click();
  await p.getByRole("button", { name: "重新加载" }).first().click();
  await p.waitForTimeout(350);
  console.log(
    "after retry",
    await p.locator(".billing-query-status").innerText(),
    "A=",
    await p.getByText("TODAY-A", { exact: true }).count(),
    "B=",
    await p.getByText("OLDER-B", { exact: true }).count(),
    "analytics calls",
    stats,
  );
  assert(!retryUrl.includes("before_id"));
  assert.equal(await p.getByText("TODAY-A", { exact: true }).count(), 0);
  assert.equal(await p.getByText("OLDER-B", { exact: true }).count(), 1);
  assert.equal(stats, 3);
}

async function channelDrafts(p, base) {
  const channels = [1, 2, 3].map((id) => ({
    id,
    name: "test-" + id,
    provider_id: id === 1 ? 2 : 1,
    enabled: true,
    has_secret: true,
    base_url: "http://example.invalid/v1",
    max_concurrent: 4,
    models: [{ model: "shared-model", vision: false }],
  }));
  let release;
  const delayed = new Promise((resolve) => (release = resolve));
  const writes = [];
  await p.route("**/api/**", async (r) => {
    const req = r.request(),
      path = new URL(req.url()).pathname,
      respond = (json) => r.fulfill({ json });
    if (path === "/api/providers")
      return respond({
        providers: [{ id: 1, name: "sim", enabled: true, connection_ids: [2, 3], models: [] }],
        ungrouped_connection_ids: [1],
      });
    if (path === "/api/channels") return respond({ channels });
    if (path.endsWith("/credentials")) return respond({ credentials: [] });
    if (path.includes("/oauth/channels/")) return respond({ binding: null });
    if (path.endsWith("/catalog")) {
      const id = Number(path.split("/")[3]);
      return respond({ channel_id: id, ok: true, models: ["saved-" + id] });
    }
    if (path.endsWith("/vision-test")) {
      await delayed;
      return respond({ ok: true, applied: true, channel_id: 2, model: "shared-model" });
    }
    if (path.endsWith("/models")) {
      await delayed;
      return respond({ ok: true, channel_id: 2, models: ["late-A"] });
    }
    if (path.startsWith("/api/channels/") && req.method() !== "GET") {
      writes.push([req.method(), path, req.postData()]);
      return respond({ ok: true });
    }
    return r.continue();
  });
  await p.goto(base + "/ui/#channels");
  const btn = (name) => p.getByRole("button", { name, exact: true }).first();
  await btn("管理模型").click();
  await btn("诊断与分组").click();
  const edit = (i) => p.getByRole("button", { name: "编辑接入", exact: true }).nth(i).click();
  const scope = p.locator(".channel-editor");
  const mapping = () => scope.locator(".tab").last().click();
  const detail = () =>
    scope.locator(".m-row").filter({ hasText: "shared-model" }).getByRole("button", { name: "详情" }).click();
  await p.getByText("全局顺序 2 / 3", { exact: true }).waitFor();
  assert(await p.getByRole("button", { name: /全局上移.*test-1/ }).isEnabled());
  console.log("18 global priority OK");
  await edit(0);
  await mapping();
  await scope.getByText("saved-2", { exact: true }).waitFor();
  await detail();
  await Promise.all([p.waitForRequest("**/vision-test"), btn("测一下能不能看图").click()]);
  await Promise.all([p.waitForRequest("**/2/models"), btn("获取上游模型").click()]);
  await scope.getByText("取消", { exact: true }).click();
  await edit(1);
  await mapping();
  await scope.getByText("saved-3", { exact: true }).waitFor();
  await detail();
  const done = Promise.all([p.waitForResponse("**/vision-test"), p.waitForResponse("**/2/models")]);
  release();
  await done;
  await p.waitForTimeout(200);
  assert.equal(await scope.getByText("late-A", { exact: true }).count(), 0);
  assert(await scope.getByText("saved-3", { exact: true }).isVisible());
  assert.equal(await scope.locator(".m-detail input[type=checkbox]").first().isChecked(), false);
  console.log("08 14 delayed replies isolated OK");
  await btn("基本信息").click();
  for (const invalid of ["-1", "1.5", "4294967296"]) {
    await scope.locator("input[inputmode=numeric]").first().fill(invalid);
    await scope.getByText("保存", { exact: true }).click();
    await scope.getByText(/并发数应为/).waitFor();
    assert.deepEqual(writes, []);
  }
  console.log("10 invalid cap rejected OK");
  p.once("dialog", (d) => d.accept());
  await scope.getByText("清空密钥", { exact: true }).click();
  await p.waitForTimeout(300);
  assert.deepEqual(writes, [["DELETE", "/api/channels/3/secret", null]]);
  console.log("09 isolated DELETE OK");
}

async function sourceParameters(p, base) {
  const channel = {
    id: 2,
    name: "test-channel",
    provider_id: 1,
    enabled: true,
    has_secret: true,
    base_url: "http://example.invalid/v1",
    max_concurrent: 4,
    models: [{ model: "shared-model" }],
    binding_generation: 3,
    protocols_sha256: "a".repeat(64),
    protocols: {
      native: ["chat"],
      allow_conversion: false,
      max_input_tokens: 10000,
      max_output_tokens: 2000,
    },
  };
  let release;
  const delayed = new Promise((resolve) => (release = resolve));
  let submitted = null;
  await p.route("**/api/**", async (r) => {
    const req = r.request(),
      path = new URL(req.url()).pathname,
      respond = (json) => r.fulfill({ json });
    if (path === "/api/providers")
      return respond({
        providers: [{ id: 1, name: "sim", enabled: true, connection_ids: [2], models: [] }],
        ungrouped_connection_ids: [],
      });
    if (path === "/api/channels") return respond({ channels: [channel] });
    if (path.endsWith("/credentials"))
      return respond({
        credentials: [
          {
            id: 18,
            enabled: true,
            label: "mock",
            kind: "api_key",
            source_ids: [2],
            models: channel.models,
            max_concurrent: 4,
            priority: 0,
          },
        ],
      });
    if (path.endsWith("/limits/discover")) return respond({ limits: {} });
    if (path.endsWith("/protocols")) {
      if (!submitted) {
        submitted = req.postDataJSON();
        await delayed;
        return r.fulfill({ status: 409, json: { error: { message: "模拟协议冲突" } } });
      }
      channel.protocols = req.postDataJSON().protocols;
      return respond({ ok: true });
    }
    return r.continue();
  });
  await p.goto(base + "/ui/#channels");
  const btn = (name) => p.getByRole("button", { name, exact: true }).first();
  await btn("管理上游 Key").click();
  await btn("编辑 Key").click();
  await btn("3 参数与转发").click();
  await p.locator("#source-max-input").fill("26000");
  assert(await btn("完成接入配置").isDisabled());
  await Promise.all([p.waitForRequest("**/protocols"), btn("保存供应方协议设置").click()]);
  assert(await btn("关闭上游 Key 管理").isDisabled());
  await p.keyboard.press("Escape");
  assert(await p.locator("dialog.provider-key-modal[open]").isVisible());
  release();
  await p
    .getByText(/模拟协议冲突/)
    .first()
    .waitFor();
  assert.equal(await p.locator("#source-max-input").inputValue(), "26000");
  assert.equal(submitted.protocols.max_input_tokens, 26000);
  assert(await btn("完成接入配置").isDisabled());
  await btn("保存供应方协议设置").click();
  await btn("完成接入配置").click();
  assert(await btn("编辑 Key").isVisible());
  console.log("11 unsaved parameters, pending Escape, 409 draft, retry OK");
}

async function priceAndKeyScopes(p, base) {
  const mock = (path, json) => p.route("**/api/" + path, (r) => r.fulfill({ json }));
  await mock("channels", {
    channels: [{ id: 1, enabled: true, name: "local", models: [{ model: "unknown-test" }] }],
  });
  await mock("billing/objects", { channels: [{ id: 1, state: "active", name: "local" }] });
  await mock("pricing/options", {
    options: [
      {
        channel_id: 1,
        model: "unknown-test",
        pricing_kind: "unknown",
        allowed_pricing_kinds: ["token", "request"],
      },
    ],
  });
  let pages = [];
  await p.route("**/api/request-pricing?*", (r) => {
    const cursor = new URL(r.request().url()).searchParams.get("before_id");
    pages.push(cursor);
    const row = {
      channel_id: 1,
      model: "unknown-test",
      is_latest: true,
      enabled: true,
      deleted: false,
      currency: "CNY",
      micro_per_call: 4000,
    };
    return r.fulfill({
      json: cursor
        ? { request_prices: [{ ...row, id: 1 }] }
        : { request_prices: [{ ...row, id: 2, model: "other" }], next_before_id: 2 },
    });
  });
  await p.goto(base + "/ui/#billing");
  await p.getByText("价格配置", { exact: true }).first().click();
  const edit = p
    .locator(".billing-price-table tbody tr")
    .filter({ hasText: "unknown-test" })
    .getByText("修改", { exact: true });
  await edit.waitFor();
  assert.deepEqual(pages, [null, "2"]);
  await edit.click();
  const kind = p.locator("#price-kind");
  await kind.waitFor();
  assert.equal(await kind.inputValue(), "request");
  assert(await kind.isDisabled());
  console.log("16 21 paged prices, older current row and edit kind lock OK");
  const account = {
    id: 2,
    username: "user",
    display_name: "test",
    role: "user",
    user_id: 2,
    enabled: true,
    created_at_ms: 1,
  };
  await mock("account/me", { account });
  await mock("account/keys", {
    keys: [
      { id: 7, name: "limited", enabled: true, policy: { allowed_services: [3] } },
      { id: 8, name: "inherit", enabled: true, policy: { allowed_services: null } },
    ],
    policy: { allowed_services: [3] },
    services: [{ id: 3, name: "test" }],
  });
  await p.goto("about:blank");
  await p.goto(base + "/ui/#keys");
  const buttons = p.getByRole("button", { name: "编辑 Key", exact: true });
  await buttons.first().click();
  const services = p.locator("#my-key-services");
  await services.waitFor();
  assert.equal(await services.inputValue(), "selected");
  assert(await services.isDisabled());
  await p.keyboard.press("Escape");
  await buttons.nth(1).click();
  await services.waitFor();
  assert(await services.isEnabled());
  assert.equal(await services.inputValue(), "all");
  console.log("17 restricted personal key cannot reset scope, inherited key still editable OK");
}

async function priceTable(p, base) {
  let n = 50;
  await p.route("**/api/pricing?*", (r) =>
    r.fulfill({
      json: {
        prices: Array.from({ length: n }, (_, i) => ({
          id: i + 1,
          model: "test-" + i,
          channel_id: 1,
          is_latest: true,
          deleted: false,
          effective: true,
          currency: "CNY",
          enabled: true,
          input_micro_per_million: 1000,
          output_micro_per_million: 1000,
          max_input_tokens: 2048,
          max_output_tokens: 1024,
        })),
      },
    }),
  );
  await p.goto(base + "/ui/#billing");
  await p.getByText("价格配置", { exact: true }).first().click();
  await p.locator(".billing-price-table tbody tr").first().waitFor();
  for (n of [50, 200, 500]) {
    const ms = await p.evaluate(async (n) => {
      let s = document.querySelector("#price-versions"),
        button = [...s.closest("section").querySelectorAll("button")].find((b) =>
          b.innerText.includes("刷新"),
        );
      if (n !== 50) {
        button.click();
        const start = performance.now();
        while (document.querySelectorAll(".billing-price-table tbody tr").length !== n) {
          if (performance.now() - start > 8000) throw Error("price table refresh timeout");
          await new Promise((r) => setTimeout(r, 80));
        }
      }
      let t = performance.now();
      s.value = "all";
      s.dispatchEvent(new Event("change", { bubbles: true }));
      await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)));
      return Math.round(performance.now() - t);
    }, n);
    console.log("price_table current-to-all", n, ms, "ms");
    await p.locator("#price-versions").selectOption("current");
    await p.waitForTimeout(200);
  }
  n = 510;
  await p.getByText("刷新价格", { exact: true }).first().click();
  await p
    .getByText(/加载更多价格/)
    .first()
    .click();
  assert.equal(await p.locator(".billing-price-table tbody tr").count(), 510);
}

main().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
