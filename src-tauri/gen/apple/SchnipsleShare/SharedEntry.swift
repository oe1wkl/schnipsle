// SPDX-License-Identifier: Apache-2.0
// One share on its way to the app (ADR-0064 rule 9): a folder in the inbox of
// the app group, with `capture.json` and the files it names. It is written
// under a name that starts with a dot and renamed when complete; the app makes
// it into notes (`schnipsle_core::shared`) and removes it.
//
// The Mac's extension is made from these files too, except
// ShareViewController.swift (scripts/mac-share.sh).

import Foundation

struct SharedEntry: Encodable {
  var version = 1
  var title = ""
  var text = ""
  var url = ""
  /// As typed; the app adds the vault's tag of captured notes.
  var tags = ""
  /// Paths relative to the entry's folder.
  var files: [String] = []
}

/// The folder of an entry that is not complete yet.
struct EntryFolder {
  /// Both also in `src-tauri/src/capturing.rs`, where a test compares them.
  #if os(macOS)
    /// Named after the team, as such a group needs no provisioning profile on the Mac.
    private static let appGroup = "F44LJ6Y4F9.cc.kraml.schnipsle"
  #else
    private static let appGroup = "group.cc.kraml.schnipsle"
  #endif
  private static let inboxName = "shared"

  private let inbox: URL
  private let folder: URL
  private let id = UUID().uuidString

  init() throws {
    guard
      let group = FileManager.default.containerURL(
        forSecurityApplicationGroupIdentifier: Self.appGroup)
    else { throw ShareError.noGroup }
    inbox = group.appendingPathComponent(Self.inboxName, isDirectory: true)
    folder = inbox.appendingPathComponent(".tmp-\(id)", isDirectory: true)
    try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
  }

  /// Copies the file at `source` into the entry, keeping its dates; returns
  /// its path in the entry. `number` keeps files of one name apart.
  func add(_ source: URL, named name: String, number: Int) throws -> String {
    let (path, target) = try place(for: name, number: number)
    try FileManager.default.copyItem(at: source, to: target)
    return path
  }

  func add(_ data: Data, named name: String, number: Int) throws -> String {
    let (path, target) = try place(for: name, number: number)
    try data.write(to: target)
    return path
  }

  /// Gives the file at `path` in the entry another name; returns its new path.
  func rename(_ path: String, to name: String) throws -> String {
    let number = (path as NSString).deletingLastPathComponent
    let safe = name.replacingOccurrences(of: "/", with: "-")
    let newPath = "\(number)/\(safe)"
    guard newPath != path else { return path }
    try FileManager.default.moveItem(
      at: folder.appendingPathComponent(path), to: folder.appendingPathComponent(newPath))
    return newPath
  }

  private func place(for name: String, number: Int) throws -> (String, URL) {
    let safe = name.replacingOccurrences(of: "/", with: "-")
    let path = "files/\(number)/\(safe)"
    let target = folder.appendingPathComponent(path)
    try FileManager.default.createDirectory(
      at: target.deletingLastPathComponent(), withIntermediateDirectories: true)
    // What a try that failed may have left.
    try? FileManager.default.removeItem(at: target)
    return (path, target)
  }

  /// Writes `capture.json` and hands the entry to the app. The name starts
  /// with the time, so the app takes entries in the order shared.
  func finish(_ entry: SharedEntry) throws {
    let json = try JSONEncoder().encode(entry)
    try json.write(to: folder.appendingPathComponent("capture.json"), options: .atomic)
    let ms = Int64(Date().timeIntervalSince1970 * 1000)
    let name = String(format: "%013lld-%@", ms, id)
    try FileManager.default.moveItem(
      at: folder, to: inbox.appendingPathComponent(name, isDirectory: true))
  }

  func discard() {
    try? FileManager.default.removeItem(at: folder)
  }
}

enum ShareError: LocalizedError {
  case noGroup
  case unreadable

  var errorDescription: String? {
    switch self {
    case .noGroup: return "This copy of Schnipsle was built without its app group."
    case .unreadable: return "The app it came from did not hand it over."
    }
  }
}
