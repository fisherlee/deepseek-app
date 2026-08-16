// 渲染 🐳 表情符号为 App 图标（1024x1024 PNG）
// 用 CoreText 的 AppleColorEmoji 字体直接绘制到位图上下文
// 用法：swift scripts/render-emoji-icon.swift（输出到项目根 app-icon.png）
import AppKit
import CoreText

let W = 1024
let H = 1024

guard let rep = NSBitmapImageRep(
  bitmapDataPlanes: nil, pixelsWide: W, pixelsHigh: H,
  bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
  colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0
) else { fatalError("无法创建位图") }

let ctx = NSGraphicsContext(bitmapImageRep: rep)!
NSGraphicsContext.current = ctx
let cg = ctx.cgContext

// 1) 背景：深海蓝渐变 + 圆角（亮蓝鲸 + 白肚皮在深底上最醒目）
//    背景与鲸鱼都裁剪进圆角路径，避免鲸鱼伸出透明角落
let rect = CGRect(x: 0, y: 0, width: W, height: H)
let path = CGPath(roundedRect: rect, cornerWidth: 200, cornerHeight: 200, transform: nil)
cg.saveGState()
cg.addPath(path)
cg.clip()

let colors = [
  CGColor(red: 0.03, green: 0.14, blue: 0.38, alpha: 1), // #082661
  CGColor(red: 0.05, green: 0.55, blue: 0.90, alpha: 1), // #0d8ce6
] as CFArray
let grad = CGGradient(colorsSpace: CGColorSpaceCreateDeviceRGB(), colors: colors, locations: [0, 1])!
cg.drawLinearGradient(grad, start: CGPoint(x: 0, y: H), end: CGPoint(x: W, y: 0), options: [])

// 2) 🐳 用 AppleColorEmoji 绘制（水平居中；垂直方向按 emoji 度量微调）
let font = CTFontCreateWithName("AppleColorEmoji" as CFString, 900, nil)
let psName = CTFontCopyPostScriptName(font) as String
print("使用字体: \(psName)")

let str = NSAttributedString(string: "\u{1F433}", attributes: [
  NSAttributedString.Key(kCTFontAttributeName as String): font
])
let line = CTLineCreateWithAttributedString(str)

var ascent: CGFloat = 0, descent: CGFloat = 0, leading: CGFloat = 0
let width = CTLineGetTypographicBounds(line, &ascent, &descent, &leading)
let totalHeight = ascent + descent
// AppleColorEmoji 的度量把可见部分略偏下，整体再上移 4%
let x = (CGFloat(W) - width) / 2
let y = (CGFloat(H) - totalHeight) / 2 + descent + CGFloat(H) * 0.04
cg.textPosition = CGPoint(x: x, y: y)
CTLineDraw(line, cg)
cg.restoreGState()

// 3) 导出 PNG
let png = rep.representation(using: .png, properties: [:])!
try! png.write(to: URL(fileURLWithPath: "app-icon.png"))
print("已生成 app-icon.png（\(png.count) bytes, 字体大小 900）")
