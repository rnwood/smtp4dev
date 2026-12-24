# Desktop App

smtp4dev has a Windows desktop edition that hosts the same web interface and email servers inside a native window, with a system tray icon instead of a browser tab or console window.

## Install and run

- **winget**: `winget install Rnwood.Smtp4dev.Desktop`
- **GitHub Releases**: download `Rnwood.Smtp4dev.Desktop-win-x64-<version>.zip`, extract it and run the desktop executable.
- The desktop edition is currently **Windows x64 only**.

The desktop app starts the smtp4dev backend on a temporary `http://127.0.0.1:<random-port>` address and opens a Photino webview window pointing at it. It does not use the configured `ServerOptions:Urls`, does not support `--tui`, and expects `ServerOptions:BasePath` to remain `/` (the window opens the root URL). Configure SMTP/IMAP/POP3 ports and other server options as usual via `appsettings.json`, environment variables or the settings dialog.

## Behaviour

- **Window close**: closes the application (the tray menu also has **Exit**).
- **Tray icon**: when enabled, the tray icon provides **Hide/Show**, **Show console/Hide console** and **Exit**. Left-clicking the tray icon toggles window visibility.
- **Minimise to tray**: enable **Minimise to system notification tray icon** in **Settings → Desktop** or set:

  ```json
  {
    "DesktopOptions": {
      "MinimiseToTrayIcon": true
    }
  }
  ```

  The default is `true` in the shipped `appsettings.json` under `DesktopOptions`. When disabled, minimizing behaves like a normal window and the tray icon is hidden. (Earlier builds used a `DesktopSettings` section, which was not bound by the app; use `DesktopOptions`.)

- **Console window**: the desktop app hides its console window at startup; use the tray menu to show it for diagnostics.

## Configuration and data

The desktop app shares the same user settings, database and certificate locations as the console app. Use the **Settings** dialog or edit the user `appsettings.json` (normally `%APPDATA%\smtp4dev\appsettings.json` on Windows). Command-line options can still be passed when launching the desktop executable.

To connect applications to the desktop app, use the same SMTP/IMAP/POP3 ports shown in the UI or Settings (defaults 25/143/110). The web UI is only reachable at the temporary localhost address used by the app window; use the console/server edition when you need a fixed web URL, HTTPS or remote browser access.

## Troubleshooting

- **No tray icon**: check that **Minimise to system notification tray icon** is enabled in **Settings → Desktop** (and `DesktopOptions:MinimiseToTrayIcon` is true).
- **Startup error dialog**: read the error and use the tray **Show console** action or check the user settings/database directory and ports.
- If the console/server edition is already running on SMTP 25, IMAP 143 or POP3 110, change the desktop app's ports first.
