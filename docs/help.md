# Something wrong?

[Back to Jellyrust](../README.md)

1. Use Jellyrust until the problem happens. If it crashed, just open it again.
2. Open the settings, at the bottom left, go to **About** and choose **Save report**. It writes a text file to your
   downloads folder.
3. [Open an issue](https://github.com/duckaleuze/jellyrust/issues), say what happened and attach the file.

The report has memory and processor use, your system and graphics card, how the latest video was decoded,
recent problems and the last crash. Addresses, user names, titles and sign-in tokens are left out. Have a
look before sharing it; Jellyrust never sends it by itself.

## Skip buttons and previews

They depend on your server. Skipping needs a plugin that finds the intros, such as Intro Skipper, and previews
need trickplay images, which you can turn on for each library.

## Help test Mac and ARM

Both pass automatic tests, but have hardly been used on real devices. If you run one, please
[open an issue](https://github.com/duckaleuze/jellyrust/issues) and say whether it works, even if
everything is fine. Useful to include: your device, whether video plays smoothly and with sound, and a
report saved after watching something for a few minutes.

## Known limits

- On Linux, the screen is kept awake during playback on Wayland, but not on X11.
