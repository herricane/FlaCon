// The release offered for download. The website workflow (.github/workflows/website.yml) rewrites
// this file on deploy, pointing at the installers copied into /dl/. This copy is for local previews.
window.FLACON_RELEASE = {
  version: "v0.1.0-alpha.5",
  base: "https://github.com/herricane/FlaCon/releases/download/v0.1.0-alpha.5/",
  files: {
    mac: { name: "FlaCon-v0.1.0-alpha.5-macos-universal.dmg", mb: 6.7 },
    windows: { name: "FlaCon-v0.1.0-alpha.5-windows-x86_64-setup.exe", mb: 2.3 },
    linux: { name: "FlaCon-v0.1.0-alpha.5-linux-amd64.deb", mb: 3.2 },
    android: { name: "FlaCon-v0.1.0-alpha.5-android.apk", mb: 12.0 },
  },
}
