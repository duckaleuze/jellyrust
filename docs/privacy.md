# Privacy and security

[Back to Jellyrust](../README.md)

- Jellyrust only talks to your server, and once a day to GitHub, to ask for the newest version number.
  Nothing about you or your server is sent. To turn that off, turn off **Tell me about new versions** in the
  settings, under **About**.
- The password is never stored. The access token is kept in
  `~/.config/jellyrust/config.json`, readable only by your user (mode 0600) but
  not encrypted. On Windows it's in `%APPDATA%\jellyrust`, inside your user
  profile, and on a Mac in `~/Library/Application Support/jellyrust`. Signing out revokes it on the server.
- TLS certificates are always verified, for both the API and video. To use a
  private certificate authority, add it to the system's trust store.
- Addresses without a scheme use HTTPS unless they're on the local network, and
  the sign-in page warns before sending a password over plain HTTP to a remote
  server.
- Credentials are only sent to the server you signed in to. Redirects aren't
  followed once you're signed in, for the API or for video, and stream addresses
  pointing elsewhere are refused.
- mpv ignores your own mpv configuration and runs without scripts or yt-dlp.
  Streams can't refer to local files.
- IDs from the server are validated before being used in URLs or file names, and
  response and image sizes are limited.
