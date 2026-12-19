# Offline Bundled Fonts

Place the following WOFF2 font files in this directory (`ui/fonts/`) for 100% offline rendering inside the Tauri v2 WebView:

- `Lato-Light.woff2` (300)
- `Lato-Regular.woff2` (400)
- `Lato-Medium.woff2` (500)
- `Lato-SemiBold.woff2` (600)
- `Lato-Bold.woff2` (700)
- `NotoMono-Regular.woff2` (400, tabular numerals)

`ui/styles.css` declares `@font-face` rules pointing to these exact local filenames with zero external CDN requests.
