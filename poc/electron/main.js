// The proof of concept's Electron test app: one window, as most Electron apps open.
const { app, BrowserWindow } = require('electron')

app.whenReady().then(() => {
  const window = new BrowserWindow({ width: 700, height: 450, title: 'Electron HUD test' })
  window.loadURL('data:text/html,' + encodeURIComponent(
    '<body style="font-family:-apple-system;padding:24px"><h1>An Electron window</h1>' +
    '<p>HudKata proof of concept.</p></body>'))
})
app.on('window-all-closed', () => app.quit())
