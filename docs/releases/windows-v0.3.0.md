Freshbos Utilities now updates itself.

- The app asks once whether it may look for a new version each time it opens. When there is one, it shows what's new, then downloads and installs it.
- **Help → Check for Updates…** looks right away.
- An update never interrupts an install, an update or a backup of your Freshbos. It waits until that is done.

## Install the app

1. Download `Freshbos-Utilities-Windows-0.3.0-Setup.exe` below and open it.
2. The app isn't signed, so if Windows shows **Windows protected your PC**, choose **More info**, then **Run anyway**.
3. If your PC doesn't have the Microsoft Visual C++ runtime that Freshbos's tools need, Setup downloads it from Microsoft and opens its installer, which asks for an administrator.
4. Open Freshbos Utilities from the Start menu.

**Have 0.2.0?** It can't update itself yet, so run this Setup over it this once. Your settings stay.

64-bit Windows 10 version 22H2 or Windows 11, including Windows 11 on ARM. On a Mac? Get [the Mac app](https://github.com/tommyent/freshbos-utilities/releases/latest).

**Good to know:** Cloudflare's own tool keeps your Cloudflare sign-in in a file in your Windows user folder, and it isn't encrypted. Use the app on a PC and account that only you use.

If you installed Freshbos with the Deploy to Cloudflare button, update it from [the banner in Freshbos](https://github.com/wesbos/freshbos/blob/main/docs/updating.md) instead.

This is an independent app and not part of the Freshbos project. The other file below is the source code of the Git included in the app, as its license asks. You don't need it to use the app.
