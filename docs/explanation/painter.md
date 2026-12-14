# The titlebar painter

`lunox-frames` is a small GTK3 program that paints things for the Lunox compositor:

- server-side titlebars, in every state;
- the theme's window shadow;
- the window menu, as a real `GtkMenu`;
- the not-responding dialog, as a real `GtkMessageDialog`.

The compositor starts it with `--serve $XDG_RUNTIME_DIR/<display>.frames.sock`, sends requests and draws the pictures it gets back. Why Lunox uses a helper at all is explained in the compositor's [Window decorations](https://github.com/lunoxos/compositor/blob/master/docs/explanation/decorations.md). This page explains how the painter works.

## Painting a titlebar

For each `RENDER` request the painter:

1. builds a `GtkHeaderBar` inside a `GtkOffscreenWindow`, with no subtitle, the window's title and GTK's titlebar style classes `titlebar` and `default-decoration` (the compact titlebar GTK uses for windows without their own);
2. adds `maximized` or `tiled` to the window's style if needed;
3. sets the backdrop state for unfocused windows;
4. swaps the maximize icon for `window-restore-symbolic` on maximized windows;
5. sets hover or pressed state on the requested button;
6. lets GTK lay out and style everything (pending events, then a forced layout; a 20 ms wait only if that gave no size);
7. draws the header bar into a Cairo ARGB32 image at the requested scale;
8. replies with the pixels, the logical height and each button's rectangle.

The button rectangles let the compositor hit-test clicks against exactly what GTK drew. The button layout comes from GTK's own `gtk-decoration-layout`, which GTK reads from `org.gnome.desktop.wm.preferences button-layout`.

GTK's animations are turned off in the painter, so every picture shows a final state. The compositor cross-fades between pictures to animate hover, press and focus.

## Painting a shadow

For a `SHADOW` request the painter draws a small decorated window (a 98-pixel box) with the theme's `decoration` style, finds where the shadow fades to nothing, crops it, and replies with the image, its insets and the 48-pixel corner size. The compositor cuts it into four corners and four edges and stretches the edges to any window size. One small image serves every window.

## Menus and dialogs

A `MENU` request opens a `GtkMenu` at the given point. Wayland does not let a client place a menu at absolute screen coordinates, so the painter creates a 1×1 invisible `gtk-layer-shell` surface at that point on the right monitor and pops the menu up from it. Labels come from GTK's own translations (`dgettext("gtk30", …)`), so the menu is translated wherever GTK is. When the user picks an item, or dismisses the menu, the painter answers with `ACTION <id> <action>`.

While a menu is open the painter queues all other requests: re-rendering titlebars during a menu grab can make GTK drop the grab.

A `HANG` request shows Mutter's not-responding dialog, with Mutter's translated strings, as a toplevel window. The compositor recognises the painter's process and attaches the dialog to the hung window. The answer is `ACTION <id> wait` or `ACTION <id> force-quit`. `CLOSE <id>` closes it if the app recovers.

## Theme changes

The painter watches GTK's theme, icon theme, font, decoration layout and dark-preference settings and sends `THEME` when any of them changes. The compositor then asks for fresh titlebars and shadows for every window.

## Failure

If the painter crashes, the compositor restarts it after a second. Windows keep their frames meanwhile. After 3 crashes within a minute the compositor stops trying and switches all windows to client-side titlebars.

## Preview mode

`lunox-frames --preview out.png` renders one titlebar to a PNG without a compositor, for theme work and debugging. See [Debugging](../debugging.md#painter-preview).
