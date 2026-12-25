# A TV or monitor on the host itself

This shows Lanterm on the first text console, with no desktop and no browser.

1. Create a user without a password whose login shell is Lanterm:

   ```sh
   echo /usr/local/bin/lanterm >> /etc/shells
   useradd --create-home --shell /usr/local/bin/lanterm viewer
   ```

2. Write the config to `/etc/lanterm/config.toml` with `lanterm discover` as root. Set
   `quit = "remote"` under `[keys]`, so the TV has no quit key. (If someone quits, the console logs in again.)
3. Copy `autologin.conf` to `/etc/systemd/system/getty@tty1.service.d/`.
4. Run `systemctl daemon-reload && systemctl restart getty@tty1`.

**Font.** For a 1080p TV, set this in `/etc/default/console-setup`, then run `setupcon --font-only`:
`CODESET="Uni3"`, `FONTFACE="TerminusBold"`, `FONTSIZE="12x24"`. That gives 160x45. If your font shows
boxes or question marks, set `glyphs = "ascii"`.

Lanterm paints the console's 16 colours itself. It knows the console by its device, so `TERM` does not matter.

**NVIDIA.** The driver owns the console only with `options nvidia-drm modeset=1 fbdev=1` in
`/etc/modprobe.d/`, followed by `update-initramfs -u` and a reboot.

**To undo it,** remove `autologin.conf` and repeat step 4.
