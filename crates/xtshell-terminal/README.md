# xtshell-terminal (xtshell 2.0)

An egui terminal widget for xtshell 2.0, forked from [egui_term](https://github.com/kemokempo/egui_term) (MIT).
Source baseline: `kemokempo/egui_term` main at `31bbc7ab8503c9518fcee5717cfa29011e59f451` (2026-07-30).

## What changed from upstream

- Updated to `egui 0.38` and `alacritty_terminal 0.26`.
- Removed the hard local-PTY/`EventLoop` binding from `TerminalBackend`.
- `TerminalBackend::new(id, ctx, input_tx, event_tx)` is now transport agnostic.
- `TerminalBackend::feed(&[u8])` feeds bytes from local PTY, SSH, serial, or Telnet.
- `TerminalBackend::size()` exposes the current grid size for PTY/SSH window-change.
- Terminal-generated replies (`Event::PtyWrite`, e.g. DSR/DA) and user input are both sent to `input_tx`.
- IME commit text is forwarded as terminal input; preedit composition is not drawn yet.

The widget still owns rendering, selection, scrolling, hyperlinks, mouse reporting, keyboard bindings,
themes, and fonts. The application owns the transport and the input/output channels.

## License

MIT. See [LICENSE](LICENSE). Original egui_term copyright and license are retained.
