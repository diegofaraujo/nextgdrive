# Changelog

All notable changes are listed here, newest first. The project follows [Semantic Versioning](https://semver.org/): since 1.0, changes that break existing setups or scripts that use the command line come only in a new major version.

Each release is also described in `data/io.github.diegofaraujo.NextGDrive.metainfo.xml` (shown by software centers), with the same version.

## [Unreleased]

### Changed

- Building from source needs Rust 1.96 or newer (it was 1.92).
- Updated the libraries used to talk to the desktop (tray icon, keyring, portals) to their current major versions, all on zbus 6. Accounts stay signed in.

### Fixed

- Flatpak: after reinstalling the system while keeping the home folder, the app did not open and only said "Incorrect secret", because the saved sign-ins could no longer be read. It now opens and asks to add each account again.

## [1.0.5] - 2027-01-02

### Fixed

- Streaming mode: if the connection dropped right after a new file reached Drive, before Drive's answer arrived, the file was uploaded again and there were two of it.
- Streaming mode: what was changed on this computer while the whole Drive was being listed (when an account is first opened, and once a day) was undone on screen until the next check for changes, up to a minute later: a new folder vanished, a deleted file came back. Nothing was lost in Drive.

### Security

- Updated zbus, the library used to talk to the desktop (D-Bus), to 5.19.2, which includes security fixes.

## [1.0.4] - 2027-01-01

### Changed

- Streaming mode: a file that a program keeps open and goes on writing is uploaded in the background once it has been unchanged for 2 seconds, instead of every 2 seconds while being written.
- Without internet, messages and notifications say so in plain words, and that a file saved meanwhile will be uploaded later, instead of showing the technical error with the address of the request.

### Fixed

- Streaming mode: files that are never uploaded (`desktop.ini`, `.DS_Store`, editors' lock files) counted as waiting to be uploaded, which kept the account from ever switching to mirror mode. They no longer count, and stay on this computer, showing again if the account goes back to streaming mode.
- Streaming mode: when a file was uploaded while a program still had it open (after an `fsync`, or a pause while writing it), the program's next write failed with "permission denied", leaving only the first part in Drive. The file now stays writable until the program closes it. Reported in #56.
- Streaming mode: a file available offline (or otherwise in the cache) could be read but not opened for editing without internet. It can now be edited, the edit is uploaded when the connection is back, and saving no longer reports an error to the program when only the upload failed. Reported in #55.
- Streaming mode: if the connection dropped, or the app was killed, while a file was being fetched to be edited, the part already fetched could be uploaded as a new version at the next start, cutting the file short in Drive.
- Streaming mode: a file opened for writing and closed without changes stayed in the list of files to upload, which kept its later versions in Drive from showing and the account from switching to mirror mode.
- Streaming mode: a file that could not be uploaded again, after having been uploaded meanwhile, was not always notified.
- Long messages at the bottom of the window were cut short. They now take as many lines as they need.

## [1.0.3] - 2026-12-19

### Changed

- Mirror mode: local copies keep their names when a file or folder with the same name joins or leaves their Drive folder. A newcomer takes the next free number (`report (3).txt`) instead of the files already there being renumbered, so a path never starts meaning another file.
- Streaming mode: files, folders and shared drives keep the names they are shown under when one with the same name joins or leaves, also after a restart, and making a file available offline by its path always picks the file shown there.

### Fixed

- Mirror mode: a folder with the same name as a selected folder, or as a folder above it, appearing in Drive (or a shared drive with the same name as the selected folder's) stopped syncing, as if the selected folder's disk were unmounted.
- Mirror mode: when files in a synced folder changed places in Drive (two files swapping names, for example, or same-name files being renumbered locally), the sync could put one file's content in another's place, upload it to the wrong file in Drive and lose a local edit that had not been uploaded yet. Files and folders now move out of each other's way first and arrive in one sync, a file that cannot move is left untouched until the next sync, and a download never replaces a file other than its own. Reported in #47.
- Streaming mode: when a file with the same name as an open file appeared in (or left) its folder in Drive, a program that saved by path could save into the other file, as a new version of it, leaving its own file unchanged.

## [1.0.2] - 2026-12-14

### Fixed

- A folder restored from the trash in a streamed account showed up empty for up to a minute, until Drive reported its files as restored. Its files now come back with it at once.

## [1.0.1] - 2026-12-14

### Changed

- New logo and app icon: a penguin in a sync cloud, shown in the app menu, the dock, the About dialog, software centers and the website.

## [1.0.0] - 2026-12-14

First stable release: Next GDrive is no longer in early development and is ready for everyday use.

### Changed

- New accounts start in Stream mode: the whole Drive appears in the account folder right away. Mirror mode is one switch away (account page, or `nextgdrive config mode <email> mirror`). An account whose folder already has files from an earlier link stays in Mirror mode, so nothing there is hidden.

### Fixed

- Saving a file in a streamed Drive could show "Could not upload … yet" with "No such file or directory", although the file was saved: it was being uploaded twice at once, when closed and by the periodic check. A file now uploads once at a time.
- Renaming a new file in a streamed Drive while it was still uploading left it in Drive under its first name; saving over a file while either one was uploading could leave a stray copy, a needless conflict copy, or the older content.

## [0.1.3] - 2026-10-29

### Changed

- Browsing a Drive shown as a folder (streaming mode) no longer waits for Google on every folder. The whole Drive's file and folder list (names, sizes, dates; no content) is kept on this computer and kept up to date from Drive's change feed, so folders open at once, also offline and right after a restart. Changes made in Drive elsewhere show within the check interval.

## [0.1.2] - 2026-10-26

### Added

- A signed Flatpak repository at https://diegofaraujo.github.io/nextgdrive/, so Flatpak installs get updates, and the project's website with its privacy policy and terms of service.

### Fixed

- Closing the window on desktops without a tray (GNOME without the AppIndicator extension, as on Fedora) quit the app and stopped syncing. It now keeps syncing in the background and says so in a notification; launching the app again shows the window, and **Quit** (Ctrl+Q) in its menu stops it. The tray icon appears as soon as the desktop can show it.

## [0.1.1] - 2026-10-24

### Added

- Flatpak: a `.flatpak` bundle for x86_64 and aarch64 with each release, and the groundwork for Flathub. Stream mode, the tray icon, start at login (through the system's Background portal) and the keyring work inside the sandbox.
- The app's own icon in the window, the dock, the tray and a new About dialog.
- Screenshots in the app's description for software centers.

### Fixed

- Start at login from an AppImage pointed to a temporary path; it now starts the AppImage file.
- `nextgdrive daemon` did not show when a streamed folder could not be mounted.

## [0.1.0] - 2026-10-24

First release.

- My Drive and shared drives, for multiple Google accounts, each in its own folder.
- Mirror mode: two-way sync of chosen folders. Deletions go to the Google Drive trash, changes on both sides keep both versions, and deleting many files asks first.
- Stream mode: the whole Drive mounted in the account folder, files downloaded on demand; files and folders available offline; a size-limited cache.
- Google Drive trash: browse and restore, also from the file manager's trash in streamed folders.
- Google Docs, Sheets and Slides as shortcuts that open in the browser.
- Tray app with notifications and start at login; command-line interface with the same features.
- English, Portuguese (Brazil) and Spanish.

[Unreleased]: https://github.com/diegofaraujo/nextgdrive/compare/v1.0.5...HEAD
[1.0.5]: https://github.com/diegofaraujo/nextgdrive/compare/v1.0.4...v1.0.5
[1.0.4]: https://github.com/diegofaraujo/nextgdrive/compare/v1.0.3...v1.0.4
[1.0.3]: https://github.com/diegofaraujo/nextgdrive/compare/v1.0.2...v1.0.3
[1.0.2]: https://github.com/diegofaraujo/nextgdrive/compare/v1.0.1...v1.0.2
[1.0.1]: https://github.com/diegofaraujo/nextgdrive/compare/v1.0.0...v1.0.1
[1.0.0]: https://github.com/diegofaraujo/nextgdrive/compare/v0.1.3...v1.0.0
[0.1.3]: https://github.com/diegofaraujo/nextgdrive/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/diegofaraujo/nextgdrive/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/diegofaraujo/nextgdrive/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/diegofaraujo/nextgdrive/releases/tag/v0.1.0
