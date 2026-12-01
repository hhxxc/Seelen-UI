import assert from "node:assert/strict";
import { test } from "node:test";
import { WindowAttention } from "@seelen-ui/lib/types";
import { type AnnouncingWindow, pickAttentionCandidate } from "./attention.ts";

function windowOf(
  id: string,
  attention: AnnouncingWindow["attention"],
  appName = "微信",
): AnnouncingWindow {
  return {
    id,
    appName,
    title: appName,
    attention,
    umid: null,
    process: { id: 1, path: null },
  };
}

test("a window that starts flashing is announced", () => {
  const last = new Map<string, WindowAttention>();
  const candidate = pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)]);
  assert.equal(candidate?.id, "a");
});

test("a window that was highlighted when the widget started is not announced later", () => {
  const last = new Map<string, WindowAttention>();
  // the first payload only seeds the memory, the caller drops the candidate it reports
  pickAttentionCandidate(last, [windowOf("a", WindowAttention.Highlighted)]);
  assert.equal(pickAttentionCandidate(last, [windowOf("a", WindowAttention.Highlighted)]), null);
});

test("a window that keeps flashing is announced only once", () => {
  const last = new Map<string, WindowAttention>();
  assert.equal(pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)])?.id, "a");
  assert.equal(pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)]), null);
});

test("flashing then highlighted is not a second announcement", () => {
  const last = new Map<string, WindowAttention>();
  pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)]);
  assert.equal(pickAttentionCandidate(last, [windowOf("a", WindowAttention.Highlighted)]), null);
});

test("attention that was cleared can be requested again", () => {
  const last = new Map<string, WindowAttention>();
  pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)]);
  pickAttentionCandidate(last, [windowOf("a", WindowAttention.None)]);
  assert.equal(pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)])?.id, "a");
});

test("the window of the app already showing a toast is skipped", () => {
  const last = new Map<string, WindowAttention>();
  const candidate = pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)], "微信");
  assert.equal(candidate, null);
  // but the request was still recorded, so it does not fire later either
  assert.equal(pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)]), null);
});

test("a window of another app is still announced while a toast is on screen", () => {
  const last = new Map<string, WindowAttention>();
  const candidate = pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing, "QQ")], "微信");
  assert.equal(candidate?.appName, "QQ");
});

test("windows that no longer exist are forgotten", () => {
  const last = new Map<string, WindowAttention>();
  pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)]);
  assert.equal(last.size, 1);
  pickAttentionCandidate(last, []);
  assert.equal(last.size, 0);
  // and a window reusing the id is announced again
  assert.equal(pickAttentionCandidate(last, [windowOf("a", WindowAttention.Flashing)])?.id, "a");
});

test("a batch of windows announces a single one", () => {
  const last = new Map<string, WindowAttention>();
  const candidate = pickAttentionCandidate(last, [
    windowOf("a", WindowAttention.Flashing, "微信"),
    windowOf("b", WindowAttention.Flashing, "QQ"),
  ]);
  assert.equal(candidate?.id, "a");
  // every window of the batch was recorded, none of them fires on the next payload
  assert.equal(
    pickAttentionCandidate(last, [
      windowOf("a", WindowAttention.Flashing, "微信"),
      windowOf("b", WindowAttention.Flashing, "QQ"),
    ]),
    null,
  );
});
