<img src="docs/images/icon.png" width="96" alt="The BosBooks Utilities icon: three white bars on teal, with a mint download badge">

# BosBooks Utilities

An app for Mac and Windows that installs [BosBooks](https://github.com/wesbos/freshbos) in your own Cloudflare account, keeps it up to date and backs it up, without a terminal. If an update gives trouble, it puts the version before it back online. BosBooks was called Freshbos until version 0.8.26, and the app works with both.

<p align="center"><img src="docs/images/start.png" width="460" alt="The first screen: Install BosBooks with an Install button, and Already have BosBooks? with a Choose button"></p>

**[Download for Mac](https://github.com/tommyent/bosbooks-utilities/releases/latest)**: macOS 13.5 or later, Apple silicon.

**[Download for Windows](https://github.com/tommyent/bosbooks-utilities/releases/tag/windows-v0.5.0)**: 64-bit Windows 10 version 22H2 or Windows 11, including Windows 11 on ARM.

There is nothing else to set up. The app brings the tools BosBooks needs (Git, Node.js and pnpm) and leaves any copies already on your computer alone.

## Install BosBooks

You need a [Cloudflare account](https://dash.cloudflare.com/sign-up). If yours is new, first turn on R2, Cloudflare's file storage, under **Storage & databases → R2**. Cloudflare asks for a card there, and BosBooks's guide explains [what is free](https://github.com/wesbos/freshbos/blob/main/docs/deploy-cloudflare.md).

1. Open BosBooks Utilities and press **Install…**. If the app already shows a BosBooks folder, choose **File → Install BosBooks…** instead.
2. Pick an empty folder and press **Install BosBooks**.
3. If a Cloudflare page opens in your browser, approve the sign-in there.
4. When the app says BosBooks is online, save the setup code and the encryption key in your password manager. The app doesn't keep them.
5. Open the address it shows and enter the setup code to finish.

<p align="center"><img src="docs/images/install.png" width="460" alt="The app ready to install: where BosBooks is downloaded from, the folder it goes into, five steps and an Install BosBooks button"></p>

<p align="center"><img src="docs/images/online.png" width="460" alt="A finished install: the new address, and the hidden setup code and encryption key, each with a Copy button"></p>

## Update BosBooks

1. If the app doesn't show your BosBooks folder yet, press **Choose…** and pick it. The app remembers it for next time.
2. Press **Update**.

The app gets the latest BosBooks release, installs what it needs and puts it online. If you changed BosBooks's code yourself, your changes are kept. When you and BosBooks changed the same files, the app stops before putting anything online and lists them.

<p align="center"><img src="docs/images/update.png" width="460" alt="A finished update: the words BosBooks is up to date, a Go Back button, and three steps with a check mark"></p>

**Used the Deploy to Cloudflare button?** Your copy lives on GitHub, so update it from [the banner in BosBooks](https://github.com/wesbos/freshbos/blob/main/docs/updating.md) instead.

Plugins stay on through an update if they were on before it.

## Go back to the version before an update

If BosBooks gives trouble after an update, the app can put the version from before it back online. **Go Back…** is there for 30 days after an update you made with the app.

1. Press **Go Back…**, then **Go Back**.
2. Press **Open Backups**. If BosBooks lists a restore point from that update, restore it: the older version can't use the database as the update left it. This also undoes what you entered since the update.

A secret you added or changed at Cloudflare since the update goes back too.

Press **Update** again only when a newer version is out. Until then, it brings back the one you left, and Cloudflare doesn't let the app make a backup. You can still download one in BosBooks under **Settings → Backups**.

## Back up BosBooks

1. If the app shows **Welcome**, press **Choose…** and pick your BosBooks folder. Then press **Back Up…**.
2. Enter your BosBooks address if the app doesn't know it yet.
3. Press **Choose Where to Save…** and pick a folder.

The app saves every record and uploaded file into a new folder there. If your BosBooks holds more than one business, it covers the first one. Getting access usually takes less than a minute, or up to 5 minutes while someone is using BosBooks.

Keep the backup private: it holds your clients' details, passwords in scrambled form and bank connections. To put the records back, use **Settings → Backups → Restore from backup** in BosBooks with the `database.sql` file. Uploaded files go back [by hand](https://github.com/wesbos/freshbos/blob/main/docs/deploy-cloudflare.md#backups).

<p align="center"><img src="docs/images/backup.png" width="460" alt="A finished backup: the folder it was saved in with a Show in Finder button, and four steps with a check mark"></p>

## If something stops

The app says what went wrong and what to do. When the fix is a command, there is a **Copy** button for it, and the command works in Terminal, or PowerShell on Windows, without installing anything. To see everything the tools printed, press **Show log**.

## What it connects to

BosBooks Utilities downloads BosBooks from its GitHub repository and packages from the npm registry, and signs in to Cloudflare with Cloudflare's own command-line tool. For a backup it also connects to your BosBooks: it adds a code that can only read, uses it, and removes it again. It has no server or analytics of its own.

It keeps the folder you chose, your BosBooks address, which version was online before the last update and the output of the last run in `~/Library/Application Support/com.tommyent.bosbooks-utilities` on a Mac and `%LOCALAPPDATA%\BosBooks Utilities` on Windows. On Windows, Cloudflare's tool keeps your sign-in in a file in your user folder that isn't encrypted, so use the app on an account that only you use.

## Install the app

### Mac

1. Download the disk image (`.dmg`) from [Releases](https://github.com/tommyent/bosbooks-utilities/releases/latest).
2. Open it and drag BosBooks Utilities to Applications.
3. Open it from Applications. When macOS asks whether to open an app downloaded from the internet, choose **Open**.

The app updates itself: it asks once whether to look for new versions on its own, and **BosBooks Utilities → Check for Updates…** looks right away.

**Have Freshbos Utilities?** That was this app's name until 0.4.0, and it can't update to the new one by itself. Install BosBooks Utilities, move Freshbos Utilities to the Trash, then choose your folder again.

### Windows

1. Download `BosBooks-Utilities-Windows-0.5.0-Setup.exe` from [the Windows release](https://github.com/tommyent/bosbooks-utilities/releases/tag/windows-v0.5.0).
2. Open it. The app isn't signed, so if Windows shows **Windows protected your PC**, choose **More info**, then **Run anyway**.
3. Open BosBooks Utilities from the Start menu.

Setup installs for your account only. If your PC doesn't have the Microsoft Visual C++ runtime that BosBooks's tools need, Setup first downloads it from Microsoft and opens its installer, which asks for an administrator. The app updates itself: it asks once whether to look for new versions each time it opens, and **Help → Check for Updates…** looks right away. To remove it, use **Settings → Apps → Installed apps**.

**Have Freshbos Utilities?** That was this app's name until 0.4.0, and it can't update to the new one by itself. Install BosBooks Utilities, remove Freshbos Utilities under **Settings → Apps → Installed apps**, then choose your folder again.

## Build from source

On a Mac, you need [Rust](https://rustup.rs) and Xcode.

```sh
git clone https://github.com/tommyent/bosbooks-utilities.git && cd bosbooks-utilities
scripts/bundle.sh      # downloads the tools, then builds dist/BosBooks Utilities.app
cargo test
```

For Windows, you need Rust with its MSVC toolchain, Visual Studio Build Tools with the C++ tools and a Windows SDK, [Inno Setup 6.7.x](https://jrsoftware.org/inno-setup/downloads#v6), Python 3 and Git Bash:

```powershell
sh windows/fetch-tools.sh    # in Git Bash: downloads the tools
powershell -ExecutionPolicy Bypass -File windows\build.ps1    # tests, then builds the Setup program in dist
```

[test-projects](test-projects/README.md) has stand-ins for trying the app without touching a Cloudflare account.

## License

[MIT](LICENSE). This is an independent app. It isn't part of the BosBooks project or affiliated with FreshBooks.

The app includes Git (GPL 2.0), Node.js and pnpm, listed with their licenses and sources in the notices for [Mac](scripts/NOTICES.txt) and [Windows](windows/NOTICES.txt). Each release has Git's source code beside the download. The window is made with [Slint](https://slint.dev).
