// Clicks inside the window of Rusted BG, for the update test.
// usage: click FROM_LEFT FROM_BOTTOM. Fails when there is no window.
import CoreGraphics
import Foundation

let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] ?? []
let names = ["Rusted BG", "rusted-bg"]
let frames = windows.filter { names.contains($0[kCGWindowOwnerName as String] as? String ?? "") && $0[kCGWindowLayer as String] as? Int == 0 }
    .compactMap { CGRect(dictionaryRepresentation: $0[kCGWindowBounds as String] as! CFDictionary) }
guard let frame = frames.first(where: { $0.width > 600 }) else { exit(1) }
print("window \(frame)")
if CommandLine.arguments.count > 2 {
    let point = CGPoint(x: frame.minX + Double(CommandLine.arguments[1])!, y: frame.maxY - Double(CommandLine.arguments[2])!)
    for kind in [CGEventType.mouseMoved, .leftMouseDown, .leftMouseUp] {
        CGEvent(mouseEventSource: nil, mouseType: kind, mouseCursorPosition: point, mouseButton: .left)!.post(tap: .cghidEventTap)
        usleep(300_000)
    }
}
