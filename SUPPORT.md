# Getting help with KernPage

## Ask or report
- **Something is broken?** Open an issue and choose **Report a problem**: [new issue](https://github.com/jmitchell238/KernPage/issues/new/choose). Say which KernPage version and Windows you use, and what you did. You can also use **File > Feedback** in KernPage.
- **An idea?** Choose **Feature request** on the same page.
- **A security problem?** Please don't post it publicly. See [SECURITY.md](SECURITY.md).
- **Installing?** See [INSTALL.md](INSTALL.md). **Updating?** See [UPDATING.md](UPDATING.md).

Issues on GitHub are public, so leave out private details. KernPage is a small volunteer project, so replies may take a while.

## Questions people ask

**Is KernPage free?**
Yes. It is free software under the GNU General Public License, version 3. There are no accounts and no subscription.

**Which Windows versions does it run on?**
Windows 10 or Windows 11 (64-bit).

**Does it open my `.pub` files?**
Yes. It opens `.pub` files saved by Publisher 2003 through 2021, and saves changes back into the same `.pub` file. It also has its own `.kern` format. KernPage is early software, so some things are not supported yet. See [docs/FEATURES.md](docs/FEATURES.md).

**Do I need Publisher installed?**
No. KernPage runs on its own.

**Why does Windows show a warning when I install?**
KernPage isn't signed with a paid code-signing certificate yet, so Windows doesn't know who made it. Click **More info**, then **Run anyway**. See [INSTALL.md](INSTALL.md).

**How do updates work?**
Open the KernPage Launcher and click **Check**. It checks a signed update list and verifies the download before installing. See [UPDATING.md](UPDATING.md).

**Where are my files and settings?**
Your publications stay wherever you save them. Settings, the recent-files list and AutoRecover copies are in `%APPDATA%\KernPage`. KernPage itself is installed in `%LOCALAPPDATA%\Programs\KernPage`.

**Does KernPage send any data?**
No. There are no accounts, analytics or crash reports. The only network use is checking for and downloading updates, and by default that happens only when you press Check. See [PRIVACY.md](PRIVACY.md).

**Why did double-clicking a `.pub` file not open KernPage?**
KernPage never takes `.pub` files over from another program. Right-click the file and choose **Open with > KernPage**. To make it the default, choose **Open with > Choose another app**, pick KernPage and tick **Always**.

**How do I uninstall it?**
Use **Windows Settings > Apps > Installed apps**. Your publications are never touched.
