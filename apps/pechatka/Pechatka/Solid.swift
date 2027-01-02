import SceneKit
import SwiftUI

/// The stamp as a body of rubber, built from the heights the desk gives.
final class Solid: @unchecked Sendable {
    let geometry: SCNGeometry
    /// Its longer side, in millimetres.
    let long: Double

    /// `value` and the two pictures are what `look_relief` answers.
    init?(value: [String: Any], heights: CGImage, colours: CGImage) {
        guard let step = (value["step"] as? NSNumber)?.floatValue, let low = (value["low"] as? NSNumber)?.floatValue,
              let high = (value["high"] as? NSNumber)?.floatValue,
              let grey = heights.dataProvider?.data as Data?, let paint = colours.dataProvider?.data as Data?,
              heights.bitsPerPixel == 16, heights.width == colours.width, heights.height == colours.height else { return nil }
        let (columns, rows) = (heights.width, heights.height)
        let (line, wide, each) = (heights.bytesPerRow, colours.bytesPerRow, colours.bitsPerPixel / 8)
        // A picture that was read holds its numbers in the order of the machine or of the file.
        let little = heights.bitmapInfo.contains(.byteOrder16Little)
        var level = [Float](repeating: low, count: columns * rows)
        var there = [Bool](repeating: false, count: columns * rows)
        var tint = [SIMD3<Float>](repeating: .zero, count: columns * rows)
        grey.withUnsafeBytes { grey in
            paint.withUnsafeBytes { paint in
                for y in 0..<rows {
                    for x in 0..<columns {
                        let (at, i) = (y * line + x * 2, y * columns + x)
                        let (a, b) = (UInt16(grey[at]), UInt16(grey[at + 1]))
                        let v = little ? b << 8 | a : a << 8 | b
                        there[i] = v > 0
                        if v > 0 { level[i] = low + Float(v - 1) / 65534 * (high - low) }
                        let p = y * wide + x * each
                        // What is shown is light, and the colours were made for the eye.
                        let c = SIMD3(Float(paint[p]), Float(paint[p + 1]), Float(paint[p + 2])) / 255
                        tint[i] = c * c * (0.25 + 0.75 * c)
                    }
                }
            }
        }
        var places = [SIMD3<Float>](), ways = [SIMD3<Float>]()
        places.reserveCapacity(columns * rows)
        ways.reserveCapacity(columns * rows)
        for y in 0..<rows {
            for x in 0..<columns {
                let at = { (x: Int, y: Int) in level[min(max(y, 0), rows - 1) * columns + min(max(x, 0), columns - 1)] }
                places.append(SIMD3((Float(x) - Float(columns - 1) / 2) * step, at(x, y), (Float(y) - Float(rows - 1) / 2) * step))
                ways.append(simd_normalize(SIMD3(at(x - 1, y) - at(x + 1, y), 2 * step, at(x, y - 1) - at(x, y + 1))))
            }
        }
        var corners = [UInt32]()
        corners.reserveCapacity(columns * rows * 6)
        for y in 0..<rows - 1 {
            for x in 0..<columns - 1 {
                let i = y * columns + x
                // Where only some corners are rubber it is the side of the stamp.
                guard there[i] || there[i + 1] || there[i + columns] || there[i + columns + 1] else { continue }
                let (a, b, c, d) = (UInt32(i), UInt32(i + 1), UInt32(i + columns), UInt32(i + columns + 1))
                corners += [a, c, b, b, c, d]
            }
        }
        if corners.isEmpty { return nil }
        // The side is of plain rubber down to its foot.
        for i in tint.indices where !there[i] {
            let (x, y) = (i % columns, i / columns)
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (u, v) = (x + dx, y + dy)
                if u >= 0, v >= 0, u < columns, v < rows, there[v * columns + u] { tint[i] = tint[v * columns + u] }
            }
        }
        func source(_ all: [SIMD3<Float>], _ what: SCNGeometrySource.Semantic) -> SCNGeometrySource {
            SCNGeometrySource(
                data: all.withUnsafeBytes { Data($0) }, semantic: what, vectorCount: all.count, usesFloatComponents: true,
                componentsPerVector: 3, bytesPerComponent: 4, dataOffset: 0, dataStride: MemoryLayout<SIMD3<Float>>.stride)
        }
        geometry = SCNGeometry(
            sources: [source(places, .vertex), source(ways, .normal), source(tint, .color)],
            elements: [SCNGeometryElement(indices: corners, primitiveType: .triangles)])
        let rubber = SCNMaterial()
        rubber.lightingModel = .physicallyBased
        rubber.roughness.contents = 0.48
        rubber.metalness.contents = 0
        rubber.isDoubleSided = true
        geometry.materials = [rubber]
        long = Double(Float(max(columns, rows)) * step)
    }
}
/// Turned with the mouse, moved with two fingers, and nearer with a pinch.
struct SolidView: NSViewRepresentable {
    let solid: Solid
    /// Changes when it is to be seen from above, or askew, again.
    let pose: Pose

    struct Pose: Equatable {
        var above = false
        var number = 0
    }
    final class Keeper {
        let stamp = SCNNode(), eye = SCNNode()
        var pose: Pose?
        var long = 0.0
    }
    func makeCoordinator() -> Keeper { Keeper() }

    func makeNSView(context: Context) -> SCNView {
        let (view, scene, keeper) = (SCNView(), SCNScene(), context.coordinator)
        scene.rootNode.addChildNode(keeper.stamp)
        keeper.eye.camera = SCNCamera()
        keeper.eye.camera?.fieldOfView = 26
        keeper.eye.camera?.zNear = 1
        keeper.eye.camera?.zFar = 2000
        scene.rootNode.addChildNode(keeper.eye)
        let lamp = SCNNode()
        lamp.light = SCNLight()
        lamp.light?.type = .directional
        lamp.light?.intensity = 1150
        lamp.light?.castsShadow = true
        lamp.light?.shadowMapSize = CGSize(width: 4096, height: 4096)
        lamp.light?.shadowSampleCount = 16
        lamp.light?.shadowRadius = 2.5
        lamp.light?.shadowColor = NSColor.black.withAlphaComponent(0.55)
        lamp.light?.orthographicScale = 75
        lamp.light?.zFar = 400
        lamp.position = SCNVector3(-60, 90, -50)
        lamp.look(at: SCNVector3Zero)
        scene.rootNode.addChildNode(lamp)
        let room = SCNNode()
        room.light = SCNLight()
        room.light?.type = .ambient
        room.light?.intensity = 480
        scene.rootNode.addChildNode(room)
        view.scene = scene
        view.pointOfView = keeper.eye
        view.backgroundColor = .underPageBackgroundColor
        view.antialiasingMode = .multisampling4X
        view.allowsCameraControl = true
        view.defaultCameraController.interactionMode = .orbitTurntable
        view.defaultCameraController.minimumVerticalAngle = 4
        view.defaultCameraController.maximumVerticalAngle = 89
        view.setAccessibilityLabel("Гума в просторі")
        return view
    }
    func updateNSView(_ view: SCNView, context: Context) {
        let keeper = context.coordinator
        if keeper.stamp.geometry !== solid.geometry { keeper.stamp.geometry = solid.geometry }
        // While it is the same stamp, the person's own view stays.
        guard keeper.pose != pose || abs(keeper.long - solid.long) > 0.5 else { return }
        (keeper.pose, keeper.long) = (pose, solid.long)
        let far = solid.long * 2.55
        let angle = (pose.above ? 88.0 : 48) * .pi / 180
        SCNTransaction.begin()
        SCNTransaction.animationDuration = pose.number == 0 ? 0 : 0.35
        keeper.eye.position = SCNVector3(0, far * sin(angle), far * cos(angle))
        keeper.eye.eulerAngles = SCNVector3(-angle, 0, 0)
        SCNTransaction.commit()
        view.pointOfView = keeper.eye
        view.defaultCameraController.target = SCNVector3Zero
    }
}
/// The rubber, with what there is to do to it.
struct Rubber: View {
    @Bindable var model: Model
    @State private var pose = SolidView.Pose()

    var body: some View {
        ZStack {
            Color(nsColor: .underPageBackgroundColor)
            if let solid = model.solid { SolidView(solid: solid, pose: pose) }
        }
        .overlay(alignment: .topTrailing) {
            HStack(spacing: 10) {
                Toggle("Під тиском", systemImage: "arrow.down.to.line", isOn: $model.pressed)
                    .toggleStyle(.button).help("Притиснути до паперу й показати, де тисне сильніше")
                Button("Згори", systemImage: "square") { pose = .init(above: true, number: pose.number + 1) }
                Button("Збоку", systemImage: "cube") { pose = .init(above: false, number: pose.number + 1) }
            }
            .padding(8).background(.regularMaterial, in: .rect(cornerRadius: 8)).padding(12)
        }
        .overlay(alignment: .bottomLeading) {
            if model.pressed {
                VStack(alignment: .leading, spacing: 4) {
                    LinearGradient(colors: [.blue, .cyan, .green, .yellow, .red], startPoint: .leading, endPoint: .trailing)
                        .frame(width: 180, height: 8).clipShape(.capsule)
                    HStack { Text("ледь торкається"); Spacer(); Text("тисне найдужче") }.font(.caption).frame(width: 180)
                }
                .padding(10).background(.regularMaterial, in: .rect(cornerRadius: 8)).padding(12)
            }
        }
    }
}
