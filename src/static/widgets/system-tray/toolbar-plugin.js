const GUIDS_TO_IGNORE = [
  "7820ae73-23e3-4229-82c1-e41cb67d5b9c", // speaker volument icon
  "7820ae74-23e3-4229-82c1-e41cb67d5b9c", // network icon
  "7820ae75-23e3-4229-82c1-e41cb67d5b9c", // battery icon
];

const items = trayIcons
  .filter((icon) => icon.isVisible && icon.isPromoted && !GUIDS_TO_IGNORE.includes(icon.guid))
  .map((icon) => {
    const onClick = `invoke(SeelenCommand.SendSystemTrayIconAction, {
        id: "${icon.sessionId}",
        action: "LeftClick",
      })`;

    const onDoubleClick = `invoke(SeelenCommand.SendSystemTrayIconAction, {
        id: "${icon.sessionId}",
        action: "LeftDoubleClick",
      })`;

    const onAuxClick = `invoke(SeelenCommand.SendSystemTrayIconAction, {
        id: "${icon.sessionId}",
        action: "MiddleClick",
      })`;

    const onContextMenu = `invoke(SeelenCommand.SendSystemTrayIconAction, {
        id: "${icon.sessionId}",
        action: "RightClick",
      })`;

    // WeChat reports new messages through a toast, never through its (hidden) window. The plugin
    // only tags the button with `--tb-tray-weixin`; the toolbar state sets `data-weixin-unread` on
    // the document while there is an unread message and the theme marks the tagged button then.
    const isWeixin = /weixin|wechat|微信/i.test(
      (icon.executablePath || "") + "|" + (icon.tooltip || ""),
    );

    return Button({
      tooltip: icon.tooltip,
      style: isWeixin ? { "--tb-tray-weixin": "true" } : {},
      onClick,
      onDoubleClick,
      onAuxClick,
      onContextMenu,
      blinking: icon.isBlinking,
      content: Image({
        path: icon.iconPath,
        version: icon.iconImageHash,
        // single color glyphs drawn for the taskbar theme, tinted by the theme instead
        isMask: icon.isGlyph,
      }),
    });
  });

const OverflowButton = Button({
  tooltip: "System Tray",
  content: Icon({ name: "IoIosArrowDropdown" }),
  onClick: `trigger("@seelen/system-tray");`,
});
items.push(OverflowButton);

if (self.placement === "left") {
  items.reverse();
}

return items;
