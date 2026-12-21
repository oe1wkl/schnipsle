// SPDX-License-Identifier: Apache-2.0
// Reads what another app shares: a page, a link, text, pictures and files.
// Files are copied into the entry without reading them into memory, as an
// extension may use little of it.

import Foundation
import UniformTypeIdentifiers
import os

private let log = Logger(subsystem: "cc.kraml.schnipsle.share", category: "items")

#if canImport(UIKit)
  import UIKit

  private typealias Picture = UIImage
#else
  import AppKit

  private typealias Picture = NSImage

  extension NSImage {
    fileprivate func pngData() -> Data? {
      tiffRepresentation.flatMap(NSBitmapImageRep.init(data:))?
        .representation(using: .png, properties: [:])
    }
  }
#endif

/// What was shared, as the form shows it first.
struct SharedItems {
  var title = ""
  var text = ""
  var url = ""
  var files: [String] = []
  /// What could not be taken, with why.
  var problems: [String] = []
  /// Files the app gave no name, such as Safari's PDF of the page.
  var unnamed: [Int] = []
}

enum SharedItemsReader {
  static func read(_ items: [NSExtensionItem], into folder: EntryFolder) async -> SharedItems {
    var found = SharedItems()
    var number = 0
    for item in items {
      for provider in item.attachments ?? [] {
        do {
          try await read(provider, number: number, into: folder, found: &found)
        } catch {
          let name = provider.suggestedName ?? "One item"
          found.problems.append("\(name): \(error.localizedDescription)")
        }
        number += 1
      }
      // A page's title, or a text sent along with pictures.
      let said = (item.attributedContentText?.string ?? "")
        .trimmingCharacters(in: .whitespacesAndNewlines)
      if !said.isEmpty, said != found.url {
        if !found.url.isEmpty {
          if found.title.isEmpty, !found.text.contains(said) { found.title = oneLine(said) }
        } else if found.text.isEmpty {
          found.text = said
        }
      }
    }
    // Safari's PDF of the page: named after the page, not "PDF document.pdf".
    if !found.url.isEmpty, !found.title.isEmpty {
      for index in found.unnamed {
        let path = found.files[index]
        let ext = (path as NSString).pathExtension
        let name = String(found.title.prefix(100)) + (ext.isEmpty ? "" : ".\(ext)")
        if let renamed = try? folder.rename(path, to: name) { found.files[index] = renamed }
      }
    }
    return found
  }

  private static func read(
    _ provider: NSItemProvider, number: Int, into folder: EntryFolder, found: inout SharedItems
  ) async throws {
    let has = { (type: UTType) in provider.hasItemConformingToTypeIdentifier(type.identifier) }
    if has(.propertyList), let page = try await page(from: provider) {
      // Safari, through SharePage.js.
      found.title = oneLine(page["title"] ?? "")
      found.url = page["url"] ?? ""
      if let text = page["text"], !text.isEmpty { found.text = text }
    } else if has(.folder) {
      found.problems.append("\(provider.suggestedName ?? "A folder"): folders are not taken.")
    } else if has(.fileURL) {
      found.files.append(try await file(from: provider, number: number, into: folder))
    } else if has(.url) {
      let url: URL = try await object(from: provider)
      found.url = url.absoluteString
    } else if has(.text), provider.suggestedName == nil {
      let text: String = try await object(from: provider)
      found.text = [found.text, text].filter { !$0.isEmpty }.joined(separator: "\n\n")
    } else {
      if provider.suggestedName == nil { found.unnamed.append(found.files.count) }
      found.files.append(try await file(from: provider, number: number, into: folder))
    }
  }

  /// What SharePage.js found on the page.
  private static func page(from provider: NSItemProvider) async throws -> [String: String]? {
    try await withCheckedThrowingContinuation { done in
      provider.loadItem(forTypeIdentifier: UTType.propertyList.identifier) { item, error in
        if let error { return done.resume(throwing: error) }
        let results = (item as? [String: Any])?[NSExtensionJavaScriptPreprocessingResultsKey]
        done.resume(returning: results as? [String: String])
      }
    }
  }

  private static func object<T: _ObjectiveCBridgeable>(from provider: NSItemProvider) async throws
    -> T where T._ObjectiveCType: NSItemProviderReading
  {
    try await withCheckedThrowingContinuation { done in
      _ = provider.loadObject(ofClass: T.self) { value, error in
        if let value {
          done.resume(returning: value)
        } else {
          done.resume(throwing: error ?? ShareError.unreadable)
        }
      }
    }
  }

  private static func file(
    from provider: NSItemProvider, number: Int, into folder: EntryFolder
  ) async throws -> String {
    let types = provider.registeredTypeIdentifiers
    log.info("Shared: \(provider.suggestedName ?? "-", privacy: .public) \(types, privacy: .public)")
    // A file from the Finder: the file itself, under its own name. What it
    // gives as a file representation is a copy named after its type, such as
    // "PDF document.pdf".
    var ownName: String?
    if provider.hasItemConformingToTypeIdentifier(UTType.fileURL.identifier),
      let url: URL = try? await object(from: provider), url.isFileURL
    {
      let name = url.lastPathComponent
      ownName = name
      let open = url.startAccessingSecurityScopedResource()
      defer { if open { url.stopAccessingSecurityScopedResource() } }
      if let path = try? folder.add(url, named: name, number: number) { return path }
    }
    // The first type is the one closest to the original.
    let type = types.first { identifier in
      guard let type = UTType(identifier) else { return false }
      return type.conforms(to: .data) && !type.conforms(to: .url)
        && type.preferredFilenameExtension != nil
    }
    if let type {
      do {
        return try await withCheckedThrowingContinuation { done in
          // The file is there only until this closure returns.
          provider.loadFileRepresentation(forTypeIdentifier: type) { url, error in
            guard let url else {
              return done.resume(throwing: error ?? ShareError.unreadable)
            }
            done.resume(
              with: Result {
                try folder.add(url, named: ownName ?? url.lastPathComponent, number: number)
              })
          }
        }
      } catch {
        log.error("No file of \(type, privacy: .public): \(error, privacy: .public)")
        // Photos on the Mac gives no file of a picture, only its bytes.
        guard let data = try? await data(of: type, from: provider) else { throw error }
        let name = ownName ?? fileName(provider.suggestedName, type: type)
        return try folder.add(data, named: name, number: number)
      }
    }
    // A picture held in memory only, as a screenshot just taken is.
    let image: Picture = try await withCheckedThrowingContinuation { done in
      guard provider.canLoadObject(ofClass: Picture.self) else {
        return done.resume(throwing: ShareError.unreadable)
      }
      _ = provider.loadObject(ofClass: Picture.self) { value, error in
        if let image = value as? Picture {
          done.resume(returning: image)
        } else {
          done.resume(throwing: error ?? ShareError.unreadable)
        }
      }
    }
    guard let png = image.pngData() else { throw ShareError.unreadable }
    return try folder.add(png, named: "Picture.png", number: number)
  }

  /// The item's bytes, for an app that gives no file of them.
  private static func data(of type: String, from provider: NSItemProvider) async throws -> Data {
    do {
      return try await withCheckedThrowingContinuation { done in
        _ = provider.loadDataRepresentation(forTypeIdentifier: type) { data, error in
          if let data {
            done.resume(returning: data)
          } else {
            done.resume(throwing: error ?? ShareError.unreadable)
          }
        }
      }
    } catch {
      log.error("No data of \(type, privacy: .public): \(error, privacy: .public)")
      return try await withCheckedThrowingContinuation { done in
        provider.loadItem(forTypeIdentifier: type) { item, error in
          switch item {
          case let data as Data: done.resume(returning: data)
          case let url as URL where url.isFileURL:
            done.resume(with: Result { try Data(contentsOf: url) })
          default: done.resume(throwing: error ?? ShareError.unreadable)
          }
        }
      }
    }
  }

  /// A name for bytes: the one the app suggests, with the type's extension.
  private static func fileName(_ suggested: String?, type: String) -> String {
    let fileType = UTType(type)
    let base = suggested ?? (fileType?.conforms(to: .image) == true ? "Picture" : "File")
    guard (base as NSString).pathExtension.isEmpty,
      let ext = fileType?.preferredFilenameExtension
    else { return base }
    return "\(base).\(ext)"
  }

  private static func oneLine(_ text: String) -> String {
    text.split(whereSeparator: \.isWhitespace).joined(separator: " ")
  }
}
