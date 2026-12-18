// A HUD, as small as it can be: one global hotkey; the first press binds the focused window and docks
// it to its edge, the top by default (R4.4); each press after slides it out of that edge or back in
// (R3.2), as a picture of it, shadow and all, in the overlay, with the window out of sight while it is
// out (its app hidden, or, with the app's other windows, minimized while the app is hidden); and the
// window stays docked when the user drags it (R2.6).
import AppKit
import Carbon
import QuartzCore
import ScreenCaptureKit

/// A global hotkey through Carbon's `RegisterEventHotKey` (A2.1), which needs no permission.
@MainActor
final class HotKey {
    static var pressed: (() -> Void)?
    private var ref: EventHotKeyRef?

    /// Ctrl+Option+Cmd+H by default.
    init?(keyCode: UInt32 = UInt32(kVK_ANSI_H), modifiers: UInt32 = UInt32(cmdKey | optionKey | controlKey)) {
        var spec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        InstallEventHandler(GetApplicationEventTarget(), { _, _, _ in
            DispatchQueue.main.async { MainActor.assumeIsolated { HotKey.pressed?() } }
            return noErr
        }, 1, &spec, nil, nil)
        let id = EventHotKeyID(signature: OSType(0x4855_4450), id: 1) // "HUDP"
        let status = RegisterEventHotKey(keyCode, modifiers, id, GetApplicationEventTarget(), 0, &ref)
        guard status == noErr else {
            log("hotkey: RegisterEventHotKey failed: \(status)")
            return nil
        }
    }

    /// Presses Ctrl+Option+Cmd+H as a person would, through the HID event tap.
    static func press(keyCode: CGKeyCode = CGKeyCode(kVK_ANSI_H)) {
        let source = CGEventSource(stateID: .hidSystemState)
        let flags: CGEventFlags = [.maskCommand, .maskAlternate, .maskControl]
        for down in [true, false] {
            let event = CGEvent(keyboardEventSource: source, virtualKey: keyCode, keyDown: down)
            event?.flags = flags
            event?.post(tap: .cghidEventTap)
        }
    }
}

@MainActor
final class Hud {
    /// The display it slides on (Display.forEdge), and the overlay over it.
    private(set) var display: Display
    var edge: Edge = .top { didSet { display = Display.forEdge(edge) } }
    private(set) var window: AXUIElement?
    private(set) var pid: pid_t = 0
    private(set) var frame: CGRect = .zero
    private(set) var shown = true { didSet { if shown { watchKeyboard() } } }
    private var busy = false
    private var picture: CGImage?
    /// Where the window is in its picture, which holds its shadow around it.
    private var pictureWindow = CGRect.zero
    /// The window's number in the window server, to see it leave the screen and come back.
    private var windowNumber: CGWindowID = 0
    private var overlayStore: Overlay?
    private var overlay: Overlay {
        if let o = overlayStore, o.display.frameAX == display.frameAX { return o }
        overlayStore?.hide()
        let o = Overlay(display: display)
        overlayStore = o
        return o
    }
    /// How the window went out of sight: its app hidden, or (an app with other windows) minimized
    /// while its app was hidden.
    private var away = "appHidden"
    /// What each press did, for the round's log.
    var events: [[String: Any]] = []
    /// What knows its window again across a restart (R2.3): kept up to date while the window lives, and
    /// as it last was once the window has gone.
    var saved: SavedHud?
    /// Awaited after the picture is taken and before it shows (the round starts its recording here:
    /// a capture while its own recording runs never answers, round 5).
    var beforeSlide: (() async -> Void)?

    /// Its id's place in `ids`, from 1 (R2.2), and its color.
    var number = 1
    var color = NSColor.systemBlue
    /// The window's frame before it was bound, given back when it is unbound.
    private(set) var originalFrame: CGRect?
    /// Pinned: R4.7's "Slide out when the focus leaves" off for this HUD, until the pin is taken away
    /// (R4.9, R10.3; #37). Its tab's colors flip; without the focus, its frame stays, just above its
    /// window. Unpinned, the focus is judged at once, as R4.7 has it.
    var pinned = false {
        didSet {
            guard pinned != oldValue else { return }
            log("hud \(number): \(pinned ? "pinned" : "unpinned")")
            events.append(["did": pinned ? "pinned" : "unpinned"])
            if framed { decorate() }
            if !pinned { focusMoved() }
        }
    }
    /// The frame around the window while it is in: three sides and the tab that alone resizes it.
    private lazy var decoration: Decoration = {
        let d = Decoration()
        d.grab = { [weak self] on in self?.draggedFrom = on ? self?.window.flatMap(AX.size) : nil }
        d.resize = { [weak self] by in self?.resize(by: by) }
        d.menu = { [weak self] e, v in self?.onTabMenu?(e, v) }
        d.click = { [weak self] in self?.tabClicked() }
        return d
    }()
    private var lastSlideEnd: UInt64 = 0
    /// Whether the frame shows, and where its resize tab is, for the round.
    var framed: Bool { decoration.visible }
    var resizeTab: CGRect { decoration.tabScreenRect }
    /// A right click on the frame's tab: HUD mode's manager gives it its menu (R4.9).
    var onTabMenu: ((NSEvent, NSView) -> Void)?

    init(display: Display) { self.display = display }

    /// The ids, in the order they're handed out (R2.2; the owner, Dec 17): 1 to 9, then 0, then A to Z.
    static let ids = Array("1234567890ABCDEFGHIJKLMNOPQRSTUVWXYZ")
    static var most: Int { ids.count }

    /// A HUD's id, by its number.
    static func label(_ n: Int) -> String {
        (1...most).contains(n) ? String(ids[n - 1]) : "?"
    }

    /// The HUD a key names: 1 to 9, 0, A to Z, a letter in either case.
    static func number(ofLabel s: String) -> Int? {
        let u = s.uppercased()
        guard s.count == 1, u.count == 1, let c = u.first, let i = ids.firstIndex(of: c) else { return nil }
        return i + 1
    }

    /// A HUD's color by its number, round the six (R2.2).
    static func color(_ n: Int) -> NSColor { Palette.colors[(n - 1) % Palette.colors.count] }

    /// A new id (R10.6): the tab shows it, in its color.
    func renumber(_ n: Int) {
        number = n
        color = Hud.color(n)
        if framed { decorate() }
    }

    /// A HUD bound to no window, for the round's pictures of HUD mode: its number, color and app.
    static func preview(number: Int, color: NSColor, pid: pid_t) -> Hud {
        let h = Hud(display: .main)
        h.number = number
        h.color = color
        h.pid = pid
        return h
    }

    func toggle() async {
        guard !busy else {
            log("hud: press ignored, busy")
            return
        }
        busy = true
        defer { busy = false }
        let t0 = now()
        let what: String
        if window == nil {
            what = bindFocused()
        } else if !shown {
            what = await slideIn()
        } else if inView {
            what = await slideOut()
        } else {
            what = goToIt()
        }
        let event: [String: Any] = ["did": what, "ms": round2(ms(since: t0)), "frame": rect(window.flatMap(AX.frame))]
        events.append(event)
        log("hud: \(event)")
    }

    /// Out, as the focus left it (R4.7): never in, nor to another Space, as a press would go.
    private func collapse() async {
        guard !busy, shown, inView else { return }
        await toggle()
    }

    // MARK: The Space it's on (R6.3, A2.6)

    /// The window server's number for `w`, a window of `pid`, if it is on the screen, so on the Space
    /// the user is on: by its frame, the front one of those with the same.
    static func onScreen(_ w: AXUIElement, pid: pid_t) -> CGWindowID? {
        guard let f = AX.frame(w) else { return nil }
        return windowsOnScreen(pid).first { i in
            guard let b = i[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b) else { return false }
            return abs(r.minX - f.minX) < 2 && abs(r.minY - f.minY) < 2 && abs(r.width - f.width) < 2 && abs(r.height - f.height) < 2
        }.flatMap { ($0[kCGWindowNumber as String] as? Int).map { CGWindowID($0) } }
    }

    private static func windowsOnScreen(_ pid: pid_t) -> [[String: Any]] {
        let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
        return list.filter { ($0[kCGWindowOwnerPID as String] as? Int32) == pid }
    }

    /// The window's number while it is on the screen: the one it had, or, if that one isn't there (an
    /// app may show another for it), the one at its frame.
    private func numberOnScreen() -> CGWindowID? {
        guard let w = window else { return nil }
        if windowNumber != 0, Self.windowsOnScreen(pid).contains(where: { ($0[kCGWindowNumber as String] as? Int) == Int(windowNumber) }) {
            return windowNumber
        }
        return Self.onScreen(w, pid: pid)
    }

    /// Whether the window is on the Space the user is on. A shown HUD's isn't, once the user goes to
    /// another Space (or hides its app).
    var inView: Bool { numberOnScreen() != nil }

    private func waitInView(seconds: Double) -> Bool {
        let t0 = now()
        while !inView {
            guard ms(since: t0) < seconds * 1000 else { return false }
            pump(0.02)
        }
        return true
    }

    /// A shown HUD on another Space: the user goes to it (the owner, Dec 15), as macOS can't bring
    /// another app's window here (A2.6).
    private func goToIt() -> String {
        guard let w = window else { return "go: no window" }
        if (AX.attribute(axApp, kAXHiddenAttribute) as? Bool) == true { setHidden(false) }
        if AX.minimized(w) == true { AX.setMinimized(w, false) }
        AX.raise(w)
        NSRunningApplication(processIdentifier: pid)?.activate()
        let there = waitInView(seconds: 2.5)
        lastSlideEnd = now()
        busy = false
        decorate()
        return "to its Space (\(there ? "in view" : "not in view after 2.5 s"))"
    }

    // MARK: Binding and docking (R2.2, R4.4)

    private func bindFocused() -> String {
        let system = AXUIElementCreateSystemWide()
        guard let app = AX.attribute(system, kAXFocusedApplicationAttribute).map({ $0 as! AXUIElement }),
              let w = AX.attribute(app, kAXFocusedWindowAttribute).map({ $0 as! AXUIElement }) else {
            return "bind: no focused window"
        }
        var p: pid_t = 0
        AXUIElementGetPid(app, &p)
        return bind(window: w, pid: p)
    }

    /// Binds `w` of the app `p` and docks it to the HUD's edge.
    @discardableResult
    func bind(window w: AXUIElement, pid p: pid_t, original: CGRect? = nil) -> String {
        window = w
        pid = p
        shown = true
        originalFrame = original ?? AX.frame(w)
        windowNumber = Self.onScreen(w, pid: p) ?? 0
        dock()
        observe(w)
        decorate()
        return "bind \(AX.title(w)) of pid \(p) to the \(edge.rawValue)"
    }

    /// Gives the window back as it was before it was bound: in view, at its first frame, no longer a HUD.
    func unbind() -> String {
        guard let w = window else { return "unbind: nothing bound" }
        restore()
        if let original = originalFrame { setFrame(w, original) }
        if let observer {
            CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .defaultMode)
        }
        observer = nil
        decoration.hide()
        window = nil
        let at = rect(AX.frame(w))
        return "unbind: back at \(at), first \(rect(originalFrame))"
    }

    /// Sets a window's frame: position, size, then position again (an app may hold the size to its
    /// display from where the window is, so a window parked half off a display shrinks: the owner's Mac,
    /// round 11).
    private func setFrame(_ w: AXUIElement, _ f: CGRect) {
        AX.setPosition(w, f.origin)
        AX.setSize(w, f.size)
        AX.setPosition(w, f.origin)
    }

    /// The window's size when its tab was grabbed, until it is let go.
    private var draggedFrom: CGSize?

    /// The tab's drag: the window is the size it had when the tab was grabbed, and `by`, the whole drag
    /// since (the right edge and the bottom follow the mouse; docked and centered, so its width changes
    /// by twice the drag), then goes back to its edge. Not added a mouse move at a time: an app rounds
    /// its window's size, so moves of a point or less were lost, all of a slow drag's height (#31).
    private func resize(by: CGSize) {
        guard let w = window, shown, !busy, let current = draggedFrom else { return }
        // The tab's corner (Decoration.tabCorner) grows the window away from it; along the edge the
        // window stays centered, so it grows both ways there.
        let size: CGSize
        switch edge {
        case .top: size = CGSize(width: current.width + by.width * 2, height: current.height + by.height)
        case .bottom: size = CGSize(width: current.width + by.width * 2, height: current.height - by.height)
        case .left: size = CGSize(width: current.width + by.width, height: current.height + by.height * 2)
        case .right: size = CGSize(width: current.width - by.width, height: current.height + by.height * 2)
        }
        let room = CGSize(width: display.visibleRight - display.visibleLeft, height: display.visibleBottom - display.visibleTop)
        let fitted = CGSize(width: min(room.width, max(160, size.width)), height: min(room.height, max(120, size.height)))
        AX.setSize(w, fitted)
        AX.setPosition(w, dockedOrigin(for: AX.size(w) ?? fitted))
        frame = AX.frame(w) ?? frame
        decorate(dragging: true)
    }

    /// The frame, on every Space as HudKata's panels are, so only while the window is on this one (a
    /// drag of its tab needn't look): above every window, or, `lowered`, just above the HUD's own, as a
    /// pinned HUD's is without the focus (R4.9); by default, where it is.
    private func decorate(dragging: Bool = false, lowered: Bool? = nil) {
        guard window != nil, shown, !busy, dragging || inView else { return decoration.hide() }
        var above: CGWindowID?
        if lowered ?? (decoration.visible && decoration.above != nil) {
            guard let n = numberOnScreen() else { return decoration.hide() }
            above = n
        }
        decoration.show(around: frame, edge: edge, number: number, color: color, mainHeight: Hud.mainHeight,
                        pinned: pinned, above: above)
    }

    /// Whether the tab wears a pinned HUD's colors, for the round.
    var tabLooksPinned: Bool { decoration.tabLooksPinned }
    /// Whether the frame is just above the HUD's window rather than above every window, for the round.
    var frameLowered: Bool { decoration.visible && decoration.above != nil }
    /// The window server's numbers for the frame's panels and the HUD's window, for the round.
    var frameWindows: (tab: Int, strips: [Int], window: Int) {
        let d = decoration.windowNumbers
        return (d.tab, d.strips, Int(numberOnScreen() ?? 0))
    }

    /// A click on the frame's tab (R4.9, #37): unpinned, the HUD is pinned; pinned, the pin goes and the
    /// HUD slides out.
    private func tabClicked() {
        guard shown, !busy else { return }
        guard pinned else {
            pinned = true
            return
        }
        pinned = false
        Task { @MainActor in await collapse() }
    }

    /// Flush with the edge, centered along it, at the window's own size, unless it doesn't fit the
    /// display (R4.4, R6.1).
    func dock() {
        guard let w = window, var size = AX.size(w) else { return }
        let room = CGSize(width: display.visibleRight - display.visibleLeft, height: display.visibleBottom - display.visibleTop)
        if size.width > room.width || size.height > room.height {
            size = CGSize(width: min(size.width, room.width), height: min(size.height, room.height))
            AX.setSize(w, size)
        }
        AX.setPosition(w, dockedOrigin(for: size))
        frame = AX.frame(w) ?? .zero
    }

    private func dockedOrigin(for size: CGSize) -> CGPoint {
        let d = display
        let centerX = ((d.visibleLeft + d.visibleRight - size.width) / 2).rounded()
        let centerY = ((d.visibleTop + d.visibleBottom - size.height) / 2).rounded()
        switch edge {
        case .top: return CGPoint(x: centerX, y: d.visibleTop)
        case .bottom: return CGPoint(x: centerX, y: d.visibleBottom - size.height)
        case .left: return CGPoint(x: d.visibleLeft, y: centerY)
        case .right: return CGPoint(x: d.visibleRight - size.width, y: centerY)
        }
    }

    /// `size`, no more than 90% of `display` either way; never larger (R4.1).
    static func capped(_ size: CGSize, to display: Display) -> CGSize {
        CGSize(width: min(size.width, (display.width * 0.9).rounded(.down)),
               height: min(size.height, (display.height * 0.9).rounded(.down)))
    }

    /// Moves the HUD to `newEdge` (R4.1): on that edge's display (Display.forEdge), its window no more
    /// than 90% of that display either way (it never grows), docked there. Out, it slides in first.
    func setEdge(_ newEdge: Edge) async -> String {
        guard let w = window else { return "edge: no window" }
        if !shown { await toggle() }
        guard shown, !busy else { return "edge: busy" }
        busy = true
        defer { busy = false }
        edge = newEdge
        if let size = AX.size(w) {
            let capped = Self.capped(size, to: display)
            if capped != size { AX.setSize(w, capped) }
        }
        dock()
        busy = false
        decorate()
        let what = "edge \(newEdge.rawValue): \(rect(AX.frame(w))) on the display at \(rect(display.frameAX))"
        events.append(["did": what])
        return what
    }

    /// The app that has the keyboard, which isn't always the frontmost one: a panel that doesn't
    /// activate its app (iTerm2's hotkey window, HUD mode's own) takes the keyboard from the front app.
    static func keyboardApp() -> pid_t? {
        let system = AXUIElementCreateSystemWide()
        AXUIElementSetMessagingTimeout(system, 0.2)
        guard let app = AX.attribute(system, kAXFocusedApplicationAttribute) else { return nil }
        var p: pid_t = 0
        guard AXUIElementGetPid(app as! AXUIElement, &p) == .success else { return nil }
        return p
    }

    /// While the HUD is in view, a look four times a second at which app has the keyboard: another
    /// app's panel can take it without making that app active, which no notification of the HUD's
    /// app tells (the owner's Mac: iTerm2's hotkey window, Dec 14). HudKata's own panels don't count.
    private var keyboardWatch: Timer?
    private var keyboardHadIt: pid_t?
    private func watchKeyboard() {
        guard keyboardWatch == nil, window != nil else { return }
        keyboardHadIt = nil
        keyboardWatch = Timer.scheduledTimer(withTimeInterval: 0.25, repeats: true) { [weak self] _ in
            MainActor.assumeIsolated { self?.keyboardTick() }
        }
    }

    /// An only window parked while another app's panel held the keyboard (slideOut): the panel's app,
    /// until it lets the keyboard go; then this app is hidden, as an only window's app is (R5.2).
    private(set) var hideWhenFree: pid_t?
    private(set) var hiddenWhileParked = false

    private func keyboardTick() {
        guard (shown || hideWhenFree != nil), window != nil else {
            keyboardWatch?.invalidate()
            keyboardWatch = nil
            return
        }
        guard let k = Self.keyboardApp(), k != keyboardHadIt else { return }
        keyboardHadIt = k
        if !shown {
            guard let holder = hideWhenFree, k != holder, k != ProcessInfo.processInfo.processIdentifier, !busy else { return }
            hideWhenFree = nil
            setHidden(true)
            hiddenWhileParked = true
            log("hud \(number): the panel let the keyboard go (to pid \(k)); its app hidden")
            events.append(["did": "hidden once the panel let go", "keyboard": Int(k)])
            return
        }
        if k != pid && k != ProcessInfo.processInfo.processIdentifier {
            log("hud \(number): the keyboard went to pid \(k)")
            focusMoved()
        }
    }

    /// Whether the window has the focus: its app frontmost, it that app's focused window, and no other
    /// app's panel holding the keyboard (HudKata's own may).
    private func hasFocus() -> Bool {
        if let k = Self.keyboardApp(), k != pid, k != ProcessInfo.processInfo.processIdentifier { return false }
        guard let w = window, NSWorkspace.shared.frontmostApplication?.processIdentifier == pid else { return false }
        let app = AXUIElementCreateApplication(pid)
        guard let focused = AX.attribute(app, kAXFocusedWindowAttribute).map({ $0 as! AXUIElement }) else { return false }
        return CFEqual(focused, w)
    }

    /// The focus moved. The frame shows only while the window has the focus (R4.9): it goes at once
    /// when the focus leaves (another app's window would cover the window but not the frame above it,
    /// and its strips would take that window's clicks), and comes back with the focus. Once the focus
    /// has settled (a quarter second, and not just after a slide in, which moves the focus itself), a
    /// shown HUD whose window hasn't the focus slides out (R4.7). While HudKata has the keyboard (HUD
    /// mode, or the HUD window pressed) the focus hasn't left: it is judged once that's over. A HUD
    /// the user left on another Space is put away there, with no slide (R6.3.2).
    private func focusMoved() {
        guard shown, !busy, window != nil else { return }
        let early = ms(since: lastSlideEnd) <= 600
        if !inView {
            decoration.hide()
        } else if !early && !hudKataHasKeyboard() && !hasFocus() {
            if pinned { decorate(lowered: true) } else { decoration.hide() }
        }
        Task { @MainActor in
            repeat { try? await Task.sleep(nanoseconds: 250_000_000) } while hudKataHasKeyboard()
            guard shown, !busy, window != nil else { return }
            guard inView else { return await putAway() }
            if hasFocus() { return decorate(lowered: false) }
            if pinned { return decorate(lowered: true) }
            decoration.hide()
            guard !early else { return }
            log("hud \(number): the focus left it; sliding out")
            await collapse()
        }
    }

    /// A mouse button pressed at `p` (Accessibility's coordinates) outside HudKata. On another window,
    /// the frame goes at once, or, pinned, goes just above the HUD's window: the news that the focus
    /// moved comes once that window is in front, with the frame, above every window, still over it
    /// (R4.9). On the HUD's own window, its sheets and menus, the menu bar or the Dock, it stays. The focus is judged after, as ever, which brings the
    /// frame back if the press didn't take it.
    func pressed(at p: CGPoint) {
        guard Self.hidesFrameOnPress, shown, !busy, decoration.visible, decoration.above == nil, let w = window else { return }
        let ours = ProcessInfo.processInfo.processIdentifier
        let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
        for i in list {
            guard let owner = i[kCGWindowOwnerPID as String] as? Int32, owner != ours,
                  (i[kCGWindowAlpha as String] as? Double) ?? 1 > 0,
                  let b = i[kCGWindowBounds as String] as? NSDictionary, let r = CGRect(dictionaryRepresentation: b), r.contains(p) else { continue }
            // The front window there. A menu, the menu bar and the Dock are above the normal level.
            guard (i[kCGWindowLayer as String] as? Int) == 0 else { return }
            if owner == pid {
                // Of the HUD's app: another of its windows, which Accessibility lists, as it doesn't a sheet.
                guard (i[kCGWindowNumber as String] as? Int) != Int(windowNumber),
                      AX.windows(pid: pid).contains(where: { o in
                          guard !CFEqual(o, w), let f = AX.frame(o) else { return false }
                          return Capture.distance(f, r) < 4
                      }) else { return }
            }
            if pinned { decorate(lowered: true) } else { decoration.hide() }
            focusMoved()
            return
        }
    }
    /// Off, for the round to compare.
    static var hidesFrameOnPress = true

    /// Whether HudKata's own HUD window has the keyboard: HUD mode's manager says.
    var hudKataHasKeyboard: () -> Bool = { false }

    /// The user went to another Space: the frame goes with its window, and the focus is judged anew.
    func spaceChanged() { focusMoved() }

    /// A parked window macOS moved or resized (the owner's Mac: it does, now and then): once it has
    /// been still 400 ms, back to where and how it was parked (R5.2).
    private var reparkPending = false
    private func reparkSoon() {
        guard !reparkPending else { return }
        reparkPending = true
        Task { @MainActor in
            while ms(since: lastChange) < 400 { try? await Task.sleep(nanoseconds: 20_000_000) }
            reparkPending = false
            guard !busy, !shown, away == "parked", let w = window, let want = parkedAt, let now = AX.frame(w) else { return }
            guard abs(now.minX - want.minX) > 0.5 || abs(now.minY - want.minY) > 0.5
                    || abs(now.width - want.width) > 0.5 || abs(now.height - want.height) > 0.5 else { return }
            setFrame(w, want)
            let event: [String: Any] = ["did": "re-parked", "from": rect(now), "to": rect(AX.frame(w))]
            events.append(event)
            log("hud \(number): \(event)")
        }
    }

    // MARK: Staying docked (R2.6, A2.8)

    private var observer: AXObserver?
    private var redockPending = false
    private var lastChange: UInt64 = 0
    /// What a drag started with, and the window's size before it.
    private var changeStartedWith = ""
    private var sizeBefore = CGSize.zero

    /// Hears the window being moved or resized, through Accessibility.
    private func observe(_ w: AXUIElement) {
        if let observer { CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .defaultMode) }
        var created: AXObserver?
        let callback: AXObserverCallback = { _, _, notification, refcon in
            guard let refcon else { return }
            let hud = Unmanaged<Hud>.fromOpaque(refcon).takeUnretainedValue()
            let name = notification as String
            MainActor.assumeIsolated { hud.changed(name) }
        }
        guard AXObserverCreate(pid, callback, &created) == .success, let created else {
            log("hud: no observer")
            return
        }
        let refcon = Unmanaged.passUnretained(self).toOpaque()
        AXObserverAddNotification(created, w, kAXMovedNotification as CFString, refcon)
        AXObserverAddNotification(created, w, kAXResizedNotification as CFString, refcon)
        // Closed (R2.3): the HUD keeps its id, and waits.
        AXObserverAddNotification(created, w, kAXUIElementDestroyedNotification as CFString, refcon)
        // Its app: the focus moving to another of its windows, or to another app (R4.7, to try).
        let app = AXUIElementCreateApplication(pid)
        AXObserverAddNotification(created, app, kAXFocusedWindowChangedNotification as CFString, refcon)
        AXObserverAddNotification(created, app, kAXApplicationDeactivatedNotification as CFString, refcon)
        AXObserverAddNotification(created, app, kAXApplicationActivatedNotification as CFString, refcon)
        CFRunLoopAddSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(created), .defaultMode)
        observer = created
    }

    private static func mouseDown() -> Bool {
        NSEvent.pressedMouseButtons != 0 || CGEventSource.buttonState(.combinedSessionState, button: .left)
    }

    /// A move or resize the HUD didn't make: once the mouse is up and the window has been still for
    /// 400 ms (round 6: a synthetic drag doesn't always show as a pressed button; round 7: macOS's
    /// tiling sets its size after 150 ms), the window goes back to its edge, keeping a new size. macOS
    /// can't stop another app's window from moving (A2.8).
    private func changed(_ notification: String) {
        if notification == (kAXUIElementDestroyedNotification as String) { return lose("closed") }
        if notification == (kAXFocusedWindowChangedNotification as String)
            || notification == (kAXApplicationDeactivatedNotification as String)
            || notification == (kAXApplicationActivatedNotification as String) {
            return focusMoved()
        }
        lastChange = now()
        if draggedFrom != nil { return }  // the tab's own drag, which docks it as it goes
        if !busy, !shown, away == "parked", window != nil { return reparkSoon() }
        guard !busy, shown, !redockPending, window != nil else { return }
        redockPending = true
        changeStartedWith = notification
        sizeBefore = frame.size
        Task { @MainActor in
            while Hud.mouseDown() || ms(since: lastChange) < 400 { try? await Task.sleep(nanoseconds: 8_000_000) }
            let settled = now()
            defer { redockPending = false }
            guard !busy, shown, let w = window, let current = AX.frame(w) else { return }
            // A drag that began as a move and changed the size is macOS tiling the window (round 7: a
            // drag from near the top edge snapped it to half the display): the size from before stays.
            var size = current.size
            let tiled = changeStartedWith == (kAXMovedNotification as String) && size != sizeBefore && sizeBefore != .zero
            if tiled {
                size = sizeBefore
                AX.setSize(w, size)
            }
            let target = dockedOrigin(for: size)
            guard tiled || abs(current.minX - target.x) > 0.5 || abs(current.minY - target.y) > 0.5 else { return }
            AX.setPosition(w, target)
            frame = AX.frame(w) ?? frame
            let event: [String: Any] = ["did": "redock after \(changeStartedWith)\(tiled ? ", untiled" : "")", "from": rect(current), "to": rect(frame),
                                        "msAfterSettled": round2(ms(since: settled))]
            events.append(event)
            log("hud: \(event)")
            decorate()
        }
    }

    // MARK: The slides (R4, R5)

    private var axApp: AXUIElement { AXUIElementCreateApplication(pid) }

    /// The picture over the window, the window out of sight under it, then the picture out past the edge.
    private func slideOut() async -> String {
        guard let w = window, let current = AX.frame(w) else { return "out: no window" }
        guard let id = numberOnScreen() else { return "out: not on this Space" }
        frame = current
        windowNumber = id
        do {
            let t0 = now()
            guard let sc = try await Capture.scWindow(id: id), sc.isOnScreen else { return "out: no picture" }
            let listed = ms(since: t0)
            let still: (image: CGImage, window: CGRect)
            do { still = try await Capture.stillWithShadow(sc, frame: frame, scale: display.scale) } catch {
                return "out: listed in \(round2(listed)) ms, then the still: \(error)"
            }
            picture = still.image
            pictureWindow = still.window
        } catch {
            return "out: \(error)"
        }
        guard let picture else { return "out: no picture" }
        decoration.hide()
        let others = AX.windows(pid: pid).filter { AX.frame($0) != nil && AX.minimized($0) != true }.count - 1
        await beforeSlide?()
        // Where the window is among the others: what covers it covers its slide (R4.2.3).
        overlay.show(picture, window: pictureWindow, at: frame, scale: display.scale, shadow: false, above: id)
        pump(0.03)
        var goneMs = 0.0
        // Another app's panel holding the keyboard while this app stays the active one (iTerm2's hotkey
        // window): hiding this app would make macOS activate another, the panel would lose the keyboard,
        // and iTerm2 closes its hotkey window then (the owner's Mac, Dec 14). So even an only window is
        // parked, and its app hidden once that panel lets the keyboard go (keyboardTick).
        let ours = ProcessInfo.processInfo.processIdentifier
        let holder = Self.keyboardApp()
        let panelHolds = holder.map { $0 != pid && $0 != ours } ?? false
            && NSWorkspace.shared.frontmostApplication?.processIdentifier == pid
        hideWhenFree = nil
        hiddenWhileParked = false
        if others > 0 || panelHolds {
            // Only this window goes, parked in the corner (the app is never hidden, so its other windows
            // stay): its top-left to the bottom-right of the right-most display, which macOS holds 40 by
            // 87 points short; the tab covers what stays on screen. (Minimized, it played the Dock's genie
            // on a real Mac, held until its app was shown again.)
            away = "parked"
            sizeAtPark = AX.size(w)
            AX.setPosition(w, Hud.parkingCorner())
            goneMs = waitMoved(from: frame.origin)
            parkedAt = settleInCorner(w)
            if others == 0 { hideWhenFree = holder }
        } else {
            away = "appHidden"
            setHidden(true)
            // The app says it's hidden before its window has gone from the screen (round 7: Electron's
            // stayed for a few frames), so wait for the window itself.
            goneMs = waitOnScreen(false)
        }
        overlay.setShadow(true)
        pump(0.02)
        overlay.slide(to: overlay.beyond(edge, of: frame), seconds: 0.2, timing: .easeIn)
        overlay.hide()
        shown = false
        log("hud slide out: \(overlay.lastSlide)")
        return "out of the \(edge.rawValue) (\(away), \(others) other windows; gone from its frame after \(goneMs) ms; parked at \(rect(parkedAt)))"
    }

    /// Out of sight with no slide, the user having gone to another Space and left it there (the owner,
    /// Dec 15: there is no seeing it slide). Parked, even an app's only window: Accessibility lists an
    /// app's windows on this Space alone, so its others aren't known, and hiding it would hide them. An
    /// app the user hid is out of sight already; a window the user minimized stays so.
    private func putAway() async {
        guard shown, !busy, let w = window, AX.minimized(w) != true else { return decoration.hide() }
        busy = true
        defer { busy = false }
        decoration.hide()
        frame = AX.frame(w) ?? frame
        // A picture for the next slide in, of the window alone: a window on another Space is in no
        // picture of the display. Without one, the last slide's if it's the window's size, or none.
        do {
            guard let sc = try await Capture.scWindow(id: windowNumber) else { throw TimedOut(seconds: 0) }
            picture = try await Capture.still(sc, scale: display.scale, shadow: false, timeout: 1)
            pictureWindow = CGRect(origin: .zero, size: frame.size)
        } catch {
            log("hud \(number): no picture on another Space: \(error)")
            if abs(pictureWindow.width - frame.width) > 1 || abs(pictureWindow.height - frame.height) > 1 { picture = nil }
        }
        hideWhenFree = nil
        hiddenWhileParked = false
        if (AX.attribute(axApp, kAXHiddenAttribute) as? Bool) == true {
            away = "appHidden"
        } else {
            away = "parked"
            sizeAtPark = AX.size(w)
            AX.setPosition(w, Hud.parkingCorner())
            parkedAt = settleInCorner(w)
        }
        shown = false
        let event: [String: Any] = ["did": "put away on another Space (\(away))", "frame": rect(frame), "parked": rect(parkedAt)]
        events.append(event)
        log("hud \(number): \(event)")
    }

    /// The picture in from past the edge, the window back under it, then the picture gone. Without a
    /// picture (putAway had none), the window alone, with no slide.
    private func slideIn() async -> String {
        guard let w = window else { return "in: no window" }
        await beforeSlide?()
        if let picture {
            overlay.show(picture, window: pictureWindow, at: frame, scale: display.scale, beyond: edge)
            pump(0.02)
            overlay.slide(to: overlay.position(of: frame), seconds: 0.2, timing: .easeOut)
            log("hud slide in: \(overlay.lastSlide)")
        }
        // On another Space, the window doesn't come onto the screen here: macOS goes to its Space as its
        // app is activated, the picture staying where it is meanwhile (the overlay is on every Space).
        if away == "parked" {
            hideWhenFree = nil
            if hiddenWhileParked {
                setHidden(false)
                _ = waitOnScreen(true, seconds: 0.5)
                hiddenWhileParked = false
            }
            let here = inView
            setFrame(w, frame)
            if here { _ = waitMoved(to: frame.origin) }
            let back = AX.frame(w)
            if let back, abs(back.height - frame.height) > 0.5 || abs(back.width - frame.width) > 0.5 { setFrame(w, frame) }
            parkedSize = ["atPark": sizeAtPark.map { ["w": $0.width, "h": $0.height] } ?? NSNull(),
                          "parked": rect(parkedAt), "back": rect(AX.frame(w)), "want": rect(frame)]
            log("hud: sizes \(parkedSize)")
            parkedAt = nil
        } else {
            setHidden(false)
            _ = waitOnScreen(true, seconds: 0.5)
        }
        let here = inView
        AX.raise(w)
        NSRunningApplication(processIdentifier: pid)?.activate()
        let there = here || waitInView(seconds: 2.5)
        // The window's own shadow is back: the picture's goes, then the picture.
        overlay.setShadow(false)
        pump(0.1)
        overlay.hide()
        shown = true
        lastSlideEnd = now()
        busy = false
        decorate()
        return "in from the \(edge.rawValue) (\(away)\(here ? "" : there ? ", on its Space" : ", not in view"))"
    }

    // MARK: Parking (R5.2, A2.3)

    private(set) var parkedAt: CGRect?
    private var sizeAtPark: CGSize?
    /// The frames of the last park and return, for the round's log.
    private(set) var parkedSize: [String: Any] = [:]

    static var mainHeight: CGFloat { NSScreen.screens.first?.frame.height ?? 0 }

    /// The top of the Dock where it may lie over the parking corner, in Accessibility's coordinates: the
    /// bottom of that display's visible frame (the corner itself, without a Dock at the bottom).
    static func dockTop(atCorner corner: CGPoint) -> CGFloat {
        guard let s = NSScreen.screens.first(where: { abs($0.frame.maxX - corner.x) < 1 && abs(mainHeight - $0.frame.minY - corner.y) < 1 }) else {
            return corner.y
        }
        return mainHeight - s.visibleFrame.minY
    }

    /// The bottom-right corner of the right-most display (of those as far right, the lowest), in
    /// Accessibility's coordinates: no display joins it there.
    static func parkingCorner() -> CGPoint {
        let screens = NSScreen.screens
        guard let s = screens.max(by: { ($0.frame.maxX, -$0.frame.minY) < ($1.frame.maxX, -$1.frame.minY) }) else { return .zero }
        return CGPoint(x: s.frame.maxX, y: mainHeight - s.frame.minY)
    }

    /// Where a window sent to the parking corner is, sent again while more of its height shows than the
    /// HUD window covers. A window taller than that display's room, coming from another display, is made
    /// to fit it and left at its top, 40 points showing down its whole side (#34); sent again, it goes.
    private func settleInCorner(_ w: AXUIElement) -> CGRect? {
        let corner = Hud.parkingCorner(), bottom = Hud.dockTop(atCorner: corner)
        parkTries = 1
        while parkTries < 4, let f = AX.frame(w), bottom - f.minY > HudWindow.size.height {
            pump(0.03)
            AX.setPosition(w, corner)
            parkTries += 1
        }
        return AX.frame(w)
    }
    /// How many times the last park took, for the round.
    private(set) var parkTries = 0

    /// Waits up to 1 s for the window server to have the HUD's window away from `from`, or at `to`.
    private func waitMoved(from: CGPoint? = nil, to: CGPoint? = nil) -> Double {
        let t0 = now()
        while ms(since: t0) < 1000 {
            let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
            if let info = list.first(where: { ($0[kCGWindowNumber as String] as? Int) == Int(windowNumber) }),
               let bounds = info[kCGWindowBounds as String] as? NSDictionary,
               let r = CGRect(dictionaryRepresentation: bounds) {
                if let from, abs(r.minX - from.x) > 0.5 || abs(r.minY - from.y) > 0.5 { break }
                if let to, abs(r.minX - to.x) < 0.5 && abs(r.minY - to.y) < 0.5 { break }
            }
            pump(0.004)
        }
        return round2(ms(since: t0))
    }

    /// Waits up to `seconds` for the HUD's window to be on the screen (`on`) or off it, by its number in the
    /// window server, and says how long. (Round 7 looked for any of the app's windows over the HUD's
    /// frame, and TextEdit's other window, overlapping it, kept every wait at its full second.)
    private func waitOnScreen(_ on: Bool, seconds: Double = 1) -> Double {
        let t0 = now()
        while ms(since: t0) < seconds * 1000 {
            let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
            let shown = list.contains { ($0[kCGWindowNumber as String] as? Int) == Int(windowNumber) }
            if shown == on { break }
            pump(0.004)
        }
        return round2(ms(since: t0))
    }

    private func setHidden(_ on: Bool) {
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, on ? kCFBooleanTrue : kCFBooleanFalse)
        wait { (AX.attribute(axApp, kAXHiddenAttribute) as? Bool) == on }
    }

    private func wait(_ done: () -> Bool) {
        let t0 = now()
        while !done() && ms(since: t0) < 2000 { pump(0.005) }
    }

    /// Brings the window back into view, as quitting must (R7.3).
    func restore() {
        guard let w = window, !shown else { return }
        if away == "parked" { setFrame(w, frame) }
        hideWhenFree = nil
        hiddenWhileParked = false
        AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        shown = true
    }
}

// MARK: Knowing the window again (R2.3, R2.8, A2.12)

/// What HudKata keeps of a HUD across a restart (R1.4): its id, edge and pin, and what knows its window
/// again: while it lives, its number and its process (the pid, and when that process started, as a pid
/// may be another's after a restart); once it has gone, its fingerprint: the app, the document, the
/// title, the frame it had shown.
struct SavedHud: Codable, Equatable {
    var id: String
    var edge: String
    var pinned: Bool
    var pid: Int32
    var started: Double
    var windowNumber: UInt32
    var bundleID: String?
    var title: String
    var document: String?
    var frame: [Double]
    var original: [Double]?
}

extension Hud {
    static func kept(_ r: CGRect) -> [Double] { [r.minX, r.minY, r.width, r.height].map { Double($0) } }
    static func keptFrame(_ a: [Double]?) -> CGRect? {
        guard let a, a.count == 4 else { return nil }
        return CGRect(x: a[0], y: a[1], width: a[2], height: a[3])
    }

    /// When process `pid` started, in seconds since 1970; nil if there is no such process.
    static func started(_ pid: pid_t) -> Double? {
        var info = kinfo_proc()
        var size = MemoryLayout<kinfo_proc>.stride
        var mib: [Int32] = [CTL_KERN, KERN_PROC, KERN_PROC_PID, pid]
        guard pid > 0, sysctl(&mib, 4, &info, &size, nil, 0) == 0, size > 0 else { return nil }
        let t = info.kp_proc.p_un.__p_starttime
        return Double(t.tv_sec) + Double(t.tv_usec) / 1_000_000
    }

    /// The file a document window shows (`AXDocument`), if it says.
    static func document(_ w: AXUIElement) -> String? { AX.attribute(w, "AXDocument") as? String }

    /// Its app's icon: a HUD whose window has gone, its app's, by its bundle id.
    var icon: NSImage? {
        if window == nil, let b = saved?.bundleID, let url = NSWorkspace.shared.urlForApplication(withBundleIdentifier: b) {
            return NSWorkspace.shared.icon(forFile: url.path)
        }
        return NSRunningApplication(processIdentifier: pid)?.icon
    }

    /// What to keep of it now (R1.4): read afresh while its window lives.
    func snapshot() -> SavedHud? {
        guard let w = window else {
            saved?.id = Hud.label(number)
            saved?.edge = edge.rawValue
            saved?.pinned = pinned
            return saved
        }
        if windowNumber == 0, shown, let n = Self.onScreen(w, pid: pid) { windowNumber = n }
        let title = AX.title(w)
        saved = SavedHud(id: Hud.label(number), edge: edge.rawValue, pinned: pinned, pid: pid,
                         started: Hud.started(pid) ?? saved?.started ?? 0, windowNumber: windowNumber,
                         bundleID: NSRunningApplication(processIdentifier: pid)?.bundleIdentifier ?? saved?.bundleID,
                         title: title.isEmpty ? (saved?.title ?? "") : title, document: Hud.document(w) ?? saved?.document,
                         frame: Hud.kept(frame), original: originalFrame.map(Hud.kept))
        return saved
    }

    /// The window has gone: closed, or its app quit (R2.3). The HUD keeps its id and fingerprint, and
    /// waits for its id (R2.4). An app HudKata hid for it is shown again.
    func lose(_ why: String) {
        guard window != nil else { return }
        if let observer {
            CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .defaultMode)
        }
        observer = nil
        if !shown && away == "appHidden" {
            AXUIElementSetAttributeValue(axApp, kAXHiddenAttribute as CFString, kCFBooleanFalse)
        }
        decoration.hide()
        overlayStore?.hide()
        window = nil
        windowNumber = 0
        picture = nil
        parkedAt = nil
        hideWhenFree = nil
        hiddenWhileParked = false
        shown = false
        events.append(["did": "its window gone: \(why)"])
        log("hud \(Hud.label(number)): its window has gone (\(why))")
    }

    /// Lets go of the window with nothing more done to it (the round's restart, once every HUD is back
    /// in view, as quitting brings them).
    func detach() {
        if let observer {
            CFRunLoopRemoveSource(CFRunLoopGetMain(), AXObserverGetRunLoopSource(observer), .defaultMode)
        }
        observer = nil
        decoration.hide()
        overlayStore?.hide()
        keyboardWatch?.invalidate()
        keyboardWatch = nil
        window = nil
    }

    /// Takes back `w`, of the app `p`, after a restart (R2.8), with the frames `s` kept: then out of
    /// sight with no slide, but a pinned HUD, which stays shown at its docked place. A window already
    /// out of sight (a crash left it so, R2.7) is taken as it is, or, pinned, brought back.
    func adopt(window w: AXUIElement, pid p: pid_t, number n: CGWindowID, saved s: SavedHud) async -> String {
        saved = s
        window = w
        pid = p
        windowNumber = n
        originalFrame = Hud.keptFrame(s.original)
        let keptShown = Hud.keptFrame(s.frame)
        let corner = Hud.parkingCorner()
        let now = AX.frame(w)
        let hidden = (AX.attribute(axApp, kAXHiddenAttribute) as? Bool) == true
        // Parked: its top-left near the parking corner's side, the rest past the display (A2.3).
        let parked = now.map { $0.minX >= corner.x - 60 && $0.maxX > corner.x } ?? false
        observe(w)
        if hidden || parked {
            frame = keptShown ?? now ?? .zero
            away = hidden ? "appHidden" : "parked"
            parkedAt = parked ? now : nil
            shown = false
            guard pinned else { return "taken back out of sight (\(away))" }
            restore()
            dock()
            decorate()
            return "taken back out of sight (\(away)), and, pinned, brought back"
        }
        shown = true
        dock()
        if pinned {
            decorate()
            return "taken back, pinned: shown"
        }
        await stow()
        return "taken back, then out of sight (\(away))"
    }

    /// Out of sight with no slide (R2.8): a picture for the next slide in, then parked, or, an app's only
    /// window, its app hidden (R5.2).
    private func stow() async {
        guard shown, !busy, let w = window, AX.minimized(w) != true else { return }
        busy = true
        defer { busy = false }
        decoration.hide()
        frame = AX.frame(w) ?? frame
        if let n = Self.onScreen(w, pid: pid) { windowNumber = n }
        do {
            guard let sc = try await Capture.scWindow(id: windowNumber), sc.isOnScreen else { throw TimedOut(seconds: 0) }
            let still = try await Capture.stillWithShadow(sc, frame: frame, scale: display.scale)
            picture = still.image
            pictureWindow = still.window
        } catch {
            picture = nil
            log("hud \(Hud.label(number)): no picture to stow with: \(error)")
        }
        let others = AX.windows(pid: pid).filter { AX.frame($0) != nil && AX.minimized($0) != true }.count - 1
        hideWhenFree = nil
        hiddenWhileParked = false
        if others > 0 {
            away = "parked"
            sizeAtPark = AX.size(w)
            AX.setPosition(w, Hud.parkingCorner())
            parkedAt = settleInCorner(w)
        } else {
            away = "appHidden"
            setHidden(true)
        }
        shown = false
        events.append(["did": "stowed (\(away))", "frame": rect(frame)])
    }
}
