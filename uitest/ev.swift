import CoreGraphics
import Foundation
let a = CommandLine.arguments
func post(_ e: CGEvent?) { e?.post(tap: .cghidEventTap); usleep(80000) }
if a[1] == "click" || a[1] == "drag" {
  let p = CGPoint(x: Double(a[2])!, y: Double(a[3])!)
  post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: p, mouseButton: .left))
  post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: p, mouseButton: .left))
  var q = p
  if a[1] == "drag" { for i in 1...8 { q = CGPoint(x: p.x + Double(i*15), y: p.y + Double(i*8)); post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDragged, mouseCursorPosition: q, mouseButton: .left)) } }
  post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: q, mouseButton: .left))
} else {
  let k = CGKeyCode(UInt16(a[2])!)
  post(CGEvent(keyboardEventSource: nil, virtualKey: k, keyDown: true))
  post(CGEvent(keyboardEventSource: nil, virtualKey: k, keyDown: false))
}
