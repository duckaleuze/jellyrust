# Changelog

## 0.4.0

### New

* **A new look:** a slim sidebar with an icon for each library, which leaves more room for posters.
  Point at an icon to see its name. The player has new controls too, and the app has a new icon.
* **Jellyrust for Mac,** for Apple silicon (M1 or newer) and macOS 12 or newer. It includes
  everything. It's brand new, so please say whether it works for you.
* **A settings window** instead of a menu, with a new **About** page that shows your version and
  checks for updates when you ask. Save report is there as well.
* **Any accent color you like,** and a choice between round and square corners.

### Better

* **Much less memory on Windows:** on our test PC, the home page went from 56 to 23 MB, and a
  playing film from 187 to 122 MB and from 40% to 20% of one processor core. Jellyrust now draws
  with Direct3D there instead of OpenGL, and decoded video stays on the graphics card. It also no
  longer needs a driver with OpenGL, which ARM computers often don't have.
* **A little less memory on Linux:** parts of mpv that Jellyrust doesn't use are no longer
  started, and the list of installed fonts is only read when a title needs one of them.
* Reports from Windows 10 before version 22H2 now show the same memory use as Task Manager.
  Until now they showed too much.

### Fixed

* If the graphics driver is restarted or updated on Windows, Jellyrust carries on where it was.

## 0.3.0

### New

* **Skip intro, recap and credits.** A button shows up when one starts, or press `S`. At the
  credits it goes to the next episode, if there is one. The server has to know where they
  are, which takes a plugin such as Intro Skipper.
* **Preview pictures** when you point at the seek bar, if the server has made them. In
  Jellyfin that's called trickplay, and it's off until you turn it on for a library.
* **Playback settings:** the gear in the player now also has speed, subtitle size and subtitle
  delay. Speed is on `[` and `]` too, and subtitle delay on `Z` and `X`.
* **Quick Connect:** sign in by entering a code on a device that's already signed in, instead
  of typing your password.
* **A notice when there's a new version.** Jellyrust asks GitHub once a day, without sending
  anything about you. To turn it off, uncheck "Tell me about new versions" in the settings menu.
* **Save report**, in the settings menu, for when something is wrong. It writes a text file to
  your downloads folder with memory and processor use, how video is decoded, recent problems
  and the last crash. Addresses, user names, titles and sign-in tokens are left out, and
  Jellyrust never sends it: you decide whether to share it.

### Help wanted

* Jellyrust seems to use more memory on Windows than on Linux. If you use Windows, please watch
  something for a few minutes, choose **Save report** while it's fresh, and attach the file to
  [an issue](https://github.com/duckaleuze/jellyrust/issues). That's what the next versions
  will be based on.

## 0.2.0

### New

* **Jellyrust for Windows**, for normal PCs (`x86_64`) and for ARM. It's a zip file that
  includes everything, and it's new, so please say whether it works for you.
* **Themes:** 24 of them, including Catppuccin, Tokyo Night, Dracula, Gruvbox, Rosé Pine,
  Nord and a light version of Jellyrust's own. They're in the settings menu, under Theme.
* This changelog.

### Fixed

* The mouse pointer turns into a hand over everything you can click. Before, it only did
  over some buttons, and not over movies, shows, episodes, the play button or icons.

## 0.1.2

### New

* Downloads for Alpine Linux, which the install script picks by itself. Nothing changes on
  other distributions.

## 0.1.1

### New

* Jellyrust is free software under the GPL-3.0 or any later version.
* Downloads are signed, so you can check that GitHub built them from the code here.

## 0.1.0

The first release: a native Jellyfin client for Linux.

* Movies and shows with search, sorting, Continue watching and Next up.
* Plays original files through mpv with hardware decoding, or transcoded with a bitrate limit.
* Audio and subtitle selection, and progress synced with the server.
* An install script and an AppImage, for normal PCs and ARM.
