import Foundation
import IOKit

public struct Controller: Identifiable, Equatable, Sendable {
    public let id: String
    public let ports: [PortKind: String]

    public init(id: String, ports: [PortKind: String]) { (self.id, self.ports) = (id, ports) }

    public func path(preferring kind: PortKind) -> String? {
        ports[kind] ?? ports[.apple] ?? ports[.wch]
    }
}

/// Finds CH340 light controllers and reports when they come and go.
@MainActor
public final class ControllerFinder {
    struct Port: Equatable {
        let location: Int
        let serial: String?
        let driver: String
        let path: String
    }

    public var onChange: (([Controller]) -> Void)?
    private var notifications: IONotificationPortRef?
    private var iterators: [io_iterator_t] = []

    public init() {}

    public func start() {
        guard notifications == nil, let port = IONotificationPortCreate(kIOMainPortDefault) else { return }
        notifications = port
        IONotificationPortSetDispatchQueue(port, .main)
        let me = Unmanaged.passUnretained(self).toOpaque()
        for event in [kIOFirstMatchNotification, kIOTerminatedNotification] {
            var iterator: io_iterator_t = 0
            IOServiceAddMatchingNotification(
                port, event, IOServiceMatching("IOSerialBSDClient"),
                { context, iterator in
                    ControllerFinder.drain(iterator)
                    let finder = Unmanaged<ControllerFinder>.fromOpaque(context!).takeUnretainedValue()
                    MainActor.assumeIsolated { finder.rescan() }
                }, me, &iterator)
            Self.drain(iterator)  // Arms the notification.
            iterators.append(iterator)
        }
        onChange?(Self.scan())
    }

    private func rescan() {
        onChange?(Self.scan())
        // Both drivers' ports settle a moment after the first event.
        Task { [weak self] in
            try? await Task.sleep(for: .milliseconds(500))
            self?.onChange?(Self.scan())
        }
    }

    public static func scan() -> [Controller] {
        #if DEBUG
        if let path = fakePort { return [Controller(id: "simulated", ports: [.apple: path])] }
        #endif
        return group(ports())
    }

    /// Debug builds can run against a pseudo-terminal in place of a controller.
    public nonisolated static var fakePort: String? {
        #if DEBUG
        ProcessInfo.processInfo.environment["BACKLIGHT_FAKE_PORT"]
        #else
        nil
        #endif
    }

    static func group(_ ports: [Port]) -> [Controller] {
        let devices = Dictionary(grouping: ports, by: \.location).sorted { $0.key < $1.key }
        let names = devices.map { $0.value[0].serial ?? "ch340" }
        return zip(devices, names).map { device, name in
            let shared = names.filter { $0 == name }.count > 1
            var found: [PortKind: String] = [:]
            for p in device.value {
                if p.driver.hasPrefix("com.apple.") { found[.apple] = p.path }
                if p.driver.hasPrefix("cn.wch.") { found[.wch] = p.path }
            }
            return Controller(id: shared ? "\(name)@\(device.key)" : name, ports: found)
        }.filter { !$0.ports.isEmpty }
    }

    private static func ports() -> [Port] {
        let match = IOServiceMatching("IOUSBHostDevice") as NSMutableDictionary
        match["idVendor"] = 6790
        match["idProduct"] = 29987
        var result: [Port] = []
        var devices: io_iterator_t = 0
        guard IOServiceGetMatchingServices(kIOMainPortDefault, match, &devices) == KERN_SUCCESS else { return [] }
        each(devices) { device in
            let location = property(device, "locationID") as? Int ?? 0
            let serial = property(device, "USB Serial Number") as? String
            var children: io_iterator_t = 0
            let deep = IOOptionBits(kIORegistryIterateRecursively)
            guard IORegistryEntryCreateIterator(device, kIOServicePlane, deep, &children) == KERN_SUCCESS else { return }
            each(children) { child in
                guard let path = property(child, "IOCalloutDevice") as? String else { return }
                var parent: io_registry_entry_t = 0
                guard IORegistryEntryGetParentEntry(child, kIOServicePlane, &parent) == KERN_SUCCESS else { return }
                defer { IOObjectRelease(parent) }
                let driver = property(parent, "CFBundleIdentifier") as? String ?? ""
                result.append(Port(location: location, serial: serial, driver: driver, path: path))
            }
        }
        return result
    }

    private static func property(_ entry: io_registry_entry_t, _ name: String) -> Any? {
        IORegistryEntryCreateCFProperty(entry, name as CFString, kCFAllocatorDefault, 0)?.takeRetainedValue()
    }
    private nonisolated static func drain(_ iterator: io_iterator_t) {
        while case let o = IOIteratorNext(iterator), o != 0 { IOObjectRelease(o) }
    }
    private static func each(_ iterator: io_iterator_t, _ body: (io_object_t) -> Void) {
        while case let o = IOIteratorNext(iterator), o != 0 {
            body(o)
            IOObjectRelease(o)
        }
        IOObjectRelease(iterator)
    }
}
