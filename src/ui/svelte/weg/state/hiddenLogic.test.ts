import assert from "node:assert/strict";
import { test } from "node:test";
import { HideMode, WegAttentionReveal } from "@seelen-ui/lib/types";
import { decideDockHidden, type DockHiddenInputs, shouldRevealByAttention } from "./hiddenLogic.ts";

const base: DockHiddenInputs = {
  hideMode: HideMode.Always,
  isTouchPrimary: false,
  isFocused: false,
  isMouseOverEdge: false,
  isOverlapped: false,
  isDraggingItem: false,
  isRevealedByAttention: false,
  inForceHideCorner: false,
};

const decide = (overrides: Partial<DockHiddenInputs> = {}) => decideDockHidden({ ...base, ...overrides });

test("Always hides an unfocused dock when the cursor is away from the edge", () => {
  assert.deepEqual(decide(), { hidden: true, flush: false });
});

test("Always keeps the dock out while the cursor is on its edge", () => {
  assert.deepEqual(decide({ isMouseOverEdge: true }), { hidden: false, flush: false });
});

test("Always keeps the dock out while its webview is focused", () => {
  assert.deepEqual(decide({ isFocused: true }), { hidden: false, flush: false });
});

test("Never always shows the dock", () => {
  assert.deepEqual(decide({ hideMode: HideMode.Never }), { hidden: false, flush: true });
});

test("OnOverlap only hides when a window overlaps the dock", () => {
  assert.deepEqual(decide({ hideMode: HideMode.OnOverlap }), { hidden: false, flush: false });
  assert.deepEqual(decide({ hideMode: HideMode.OnOverlap, isOverlapped: true }), {
    hidden: true,
    flush: false,
  });
});

test("a touch-only device never autohides", () => {
  assert.deepEqual(decide({ isTouchPrimary: true }), { hidden: false, flush: true });
});

test("dragging an item forces the dock out of hiding, and applies at once", () => {
  assert.deepEqual(decide({ isDraggingItem: true }), { hidden: false, flush: true });
});

test("dragging wins over a stale hide decision even with the cursor at the edge", () => {
  assert.deepEqual(decide({ isDraggingItem: true, isMouseOverEdge: true }), {
    hidden: false,
    flush: true,
  });
});

test("a window asking for attention keeps the dock revealed", () => {
  assert.deepEqual(decide({ isRevealedByAttention: true }), { hidden: false, flush: false });
});

test("attention reveal does not resurrect a dock the hide mode already shows", () => {
  assert.deepEqual(decide({ hideMode: HideMode.Never, isRevealedByAttention: true }), {
    hidden: false,
    flush: true,
  });
});

test("the force-hide corner wins over a reveal", () => {
  assert.deepEqual(decide({ isRevealedByAttention: true, inForceHideCorner: true }), {
    hidden: true,
    flush: true,
  });
});

test("the force-hide corner wins over a drag in progress", () => {
  assert.deepEqual(decide({ isDraggingItem: true, inForceHideCorner: true }), {
    hidden: true,
    flush: true,
  });
});

const attention = (overrides: Partial<Parameters<typeof shouldRevealByAttention>[0]> = {}) =>
  shouldRevealByAttention({
    reveal: WegAttentionReveal.UntilActivated,
    hasFlashing: false,
    hasHighlighted: false,
    highlightedExpired: false,
    ...overrides,
  });

test("Never ignores attention completely", () => {
  assert.equal(attention({ reveal: WegAttentionReveal.Never, hasFlashing: true }), false);
});

test("WhileFlashing only reacts to a live flash", () => {
  const reveal = WegAttentionReveal.WhileFlashing;
  assert.equal(attention({ reveal, hasFlashing: true }), true);
  assert.equal(attention({ reveal, hasHighlighted: true }), false);
});

test("UntilActivated reveals while the window is still flashing", () => {
  assert.equal(attention({ hasFlashing: true }), true);
});

test("UntilActivated reveals a fresh highlight", () => {
  assert.equal(attention({ hasHighlighted: true }), true);
});

test("UntilActivated stops revealing once the highlight went stale", () => {
  assert.equal(attention({ hasHighlighted: true, highlightedExpired: true }), false);
});

test("an expired highlight does not suppress a new flash", () => {
  assert.equal(attention({ hasFlashing: true, hasHighlighted: true, highlightedExpired: true }), true);
});

test("no attention means no reveal", () => {
  assert.equal(attention(), false);
});
