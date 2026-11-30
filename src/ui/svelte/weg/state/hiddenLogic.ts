import { HideMode, WegAttentionReveal } from "@seelen-ui/lib/types";

/** Everything the dock autohide decision depends on, already resolved to plain values. */
export interface DockHiddenInputs {
  hideMode: HideMode;
  /** the device has no fine pointer (touch only), the dock is then never hidden automatically */
  isTouchPrimary: boolean;
  /** this dock webview is the focused window right now */
  isFocused: boolean;
  /** the cursor is on the screen edge where the dock lives */
  isMouseOverEdge: boolean;
  /** some window overlaps the dock's hitbox (only used by `OnOverlap`) */
  isOverlapped: boolean;
  /** the user is dragging an item of the dock */
  isDraggingItem: boolean;
  /** a window shown on the dock asks for attention and the user wants to see it */
  isRevealedByAttention: boolean;
  /** the cursor is parked in the screen corner used to force the dock out of the way */
  inForceHideCorner: boolean;
}

export interface DockHiddenDecision {
  hidden: boolean;
  /** apply the decision without waiting for the delay (the state is not a user gesture) */
  flush: boolean;
}

/**
 * The autohide decision table, kept pure so it can be tested without runes.
 *
 * Order matters and is part of the behaviour: the hide mode gives the base, then a drag forces
 * the dock out, then an attention reveal can cancel the hiding, and the force-hide corner always
 * wins over everything.
 */
export function decideDockHidden(inputs: DockHiddenInputs): DockHiddenDecision {
  const { isTouchPrimary, isFocused, isMouseOverEdge } = inputs;

  let hidden: boolean;
  let flush: boolean;

  switch (inputs.hideMode) {
    case HideMode.Always:
      hidden = !isTouchPrimary && !isFocused && !isMouseOverEdge;
      flush = isTouchPrimary;
      break;
    case HideMode.OnOverlap:
      hidden = !isTouchPrimary && inputs.isOverlapped && !isFocused && !isMouseOverEdge;
      flush = isTouchPrimary;
      break;
    case HideMode.Never:
    default:
      hidden = false;
      flush = true;
  }

  if (inputs.isDraggingItem) {
    hidden = false;
    flush = true;
  }

  if (hidden && inputs.isRevealedByAttention) {
    hidden = false;
  }

  if (inputs.inForceHideCorner) {
    hidden = true;
    flush = true;
  }

  return { hidden, flush };
}

export interface AttentionRevealInputs {
  reveal: WegAttentionReveal;
  /** some window shown on the dock is flashing right now */
  hasFlashing: boolean;
  /** some window shown on the dock ended its flash still highlighted */
  hasHighlighted: boolean;
  /** the highlight has been sitting there longer than the reveal grace period */
  highlightedExpired: boolean;
}

/**
 * Whether a window asking for attention should pull the dock out of hiding.
 *
 * A flash that ends "lit" leaves the window `Highlighted` until it is activated (the native
 * taskbar behaves the same), so `UntilActivated` alone would hold the dock out for as long as the
 * user ignores the notification — days, in practice, since the dock is what they look at. The
 * reveal is therefore limited to a grace period: long enough to show which app wants something,
 * short enough that a forgotten notification can not keep the dock on screen for ever. A window
 * that is *still* flashing keeps its vote, which is what `WhileFlashing` is for.
 */
export function shouldRevealByAttention(inputs: AttentionRevealInputs): boolean {
  if (inputs.reveal === WegAttentionReveal.Never) {
    return false;
  }
  if (inputs.hasFlashing) {
    return true;
  }
  if (inputs.reveal === WegAttentionReveal.WhileFlashing) {
    return false;
  }
  return inputs.hasHighlighted && !inputs.highlightedExpired;
}
