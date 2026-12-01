# iOS release channels

| Channel | Git branch | Bundle ID | IPA |
| --- | --- | --- | --- |
| Stable | release/ios-stable | fun.nightwell.music | Nightwell-Music-stable.ipa |
| Test | fix/ios-swipe-reversal-20261122 | fun.nightwell.music.test | Nightwell-Music-test.ipa |

Stable starts at the last successful Music Identity Russian-weekday build (run 46608311342), before the ambient edge glow and home rhythm gesture changes. Keep new features on the test branch. Promote reviewed commits to the stable branch only after approval and device testing; do not merge the entire experimental branch automatically.

The test CI checkout configures a different display name (Nightwell Test), amber T launcher badge, bundle identifiers for the app and widget, widget app group, widget pairing namespace and URL scheme. Stable retains its existing identifiers and icon. The script runs only in the build checkout and validates packaged metadata before upload. Both clients use the same production backend; account data (favorites, playlists, subscription and device registration) are not isolated. Local settings, caches and downloads belong to each separate app container. AltStore may re-sign and alter effective identifiers/app groups, so verify side-by-side installation and widget isolation on device.

A free signing account may have limits on active sideloaded apps and registered app IDs. Both clients contain an app extension, and keeping both extensions may consume additional IDs.
