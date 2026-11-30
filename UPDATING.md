# Updating KernPage

## With the KernPage Launcher
1. Open **KernPage Launcher** from the Start menu.
2. Click **Check**.
3. If there is a new version, the Launcher downloads it and installs it.

Updates are listed in a signed update list. Before it installs anything, the Launcher checks each download for its signature, its SHA-256 and its exact size, over HTTPS. If a check fails, nothing is installed.

By default KernPage does not look for updates by itself. Nothing is sent until you press **Check**. If you turn on automatic checks in the Launcher, the editor can also check quietly and show an "Update available" bar. See [PRIVACY.md](PRIVACY.md) for exactly what is sent.

The Launcher can also go back to an older version if a new one gives you trouble.

## By hand
1. Go to the [latest release](https://github.com/jmitchell238/KernPage/releases/latest).
2. Download `KernPage-<version>-Setup.exe` and run it over the old version.

You don't need to uninstall first. Windows may show the same SmartScreen warning as the first time; see [INSTALL.md](INSTALL.md).

## Your files and settings
Your publications and your settings are kept. Installing a newer version replaces the program in place and doesn't touch your publications. Your desktop shortcut choices are remembered too.

For silent installs and other details for IT departments, see [packaging/windows/INSTALLATION.md](packaging/windows/INSTALLATION.md).
