// SPDX-License-Identifier: Apache-2.0
// The share sheet's form (ADR-0064 rule 9): the title, the text, the files and
// the tags of the note, to check before it goes to Schnipsle.

import SwiftUI

@MainActor
final class ShareModel: ObservableObject {
  @Published var title = ""
  @Published var text = ""
  @Published var tags = ""
  @Published private(set) var url = ""
  @Published private(set) var files: [String] = []
  @Published private(set) var problems: [String] = []
  @Published private(set) var loading = true
  @Published var failure: String?

  private var folder: EntryFolder?
  private let done: () -> Void
  private let cancelled: () -> Void

  init(done: @escaping () -> Void, cancelled: @escaping () -> Void) {
    self.done = done
    self.cancelled = cancelled
  }

  func load(_ items: [NSExtensionItem]) async {
    defer { loading = false }
    do {
      let folder = try EntryFolder()
      self.folder = folder
      let found = await SharedItemsReader.read(items, into: folder)
      title = found.title
      text = found.text
      url = found.url
      files = found.files
      problems = found.problems
    } catch {
      problems = [error.localizedDescription]
    }
  }

  var fileNames: [String] { files.map { ($0 as NSString).lastPathComponent } }

  private var hasWords: Bool {
    [title, text, url].contains { !$0.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }
  }

  var canSave: Bool { !loading && folder != nil && (hasWords || !files.isEmpty) }

  /// A single file gives the note its name unless a title is typed; a text
  /// file gives it its text, whose first line is the title.
  var titlePrompt: String {
    guard files.count == 1 else { return "Title" }
    let name = fileNames[0] as NSString
    let isText = ["md", "markdown", "txt"].contains(name.pathExtension.lowercased())
    return isText ? "Title" : name.deletingPathExtension
  }

  var filesNote: String? {
    guard files.count > 1 else { return nil }
    return hasWords
      ? "The \(files.count) files go into one note."
      : "Each of the \(files.count) files becomes a note of its own. "
        + "Type a title or a text to keep them in one note."
  }

  func save() {
    if let wrong = TagNames.firstWrong(in: tags) {
      failure =
        "“\(wrong)” is not a tag. Use letters, digits, _ and -, with at least one letter, "
        + "and / between levels."
      return
    }
    do {
      try folder?.finish(
        SharedEntry(title: title, text: text, url: url, tags: tags, files: files))
      done()
    } catch {
      failure = "Not saved: \(error.localizedDescription)"
    }
  }

  func cancel() {
    folder?.discard()
    cancelled()
  }
}

struct ShareForm: View {
  @ObservedObject var model: ShareModel

  var body: some View {
    framed
      .alert(
        "Schnipsle",
        isPresented: Binding(
          get: { model.failure != nil }, set: { if !$0 { model.failure = nil } })
      ) {
        Button("OK", role: .cancel) {}
      } message: {
        Text(model.failure ?? "")
      }
  }

  #if os(macOS)
    /// The Mac's share sheet has no bar for the buttons, so they are below the form.
    private var framed: some View {
      VStack(spacing: 0) {
        form.formStyle(.grouped)
        HStack {
          Spacer()
          Button("Cancel", role: .cancel, action: model.cancel)
            .keyboardShortcut(.cancelAction)
          Button("Save", action: model.save)
            .keyboardShortcut(.return, modifiers: .command)
            .buttonStyle(.borderedProminent)
            .disabled(!model.canSave)
        }
        .padding()
      }
      .frame(width: 440, height: 460)
    }
  #else
    private var framed: some View {
      NavigationStack {
        form
          .navigationTitle("Schnipsle")
          .navigationBarTitleDisplayMode(.inline)
          .toolbar {
            ToolbarItem(placement: .cancellationAction) {
              Button("Cancel", action: model.cancel)
            }
            ToolbarItem(placement: .confirmationAction) {
              Button("Save", action: model.save).disabled(!model.canSave)
            }
          }
      }
    }
  #endif

  private var form: some View {
    Form {
      if model.loading {
        ProgressView().frame(maxWidth: .infinity)
      } else {
        fields
      }
    }
  }

  @ViewBuilder private var fields: some View {
    Section {
      TextField("Title", text: $model.title, prompt: Text(model.titlePrompt), axis: .vertical)
        .font(.headline)
      TextField("Text", text: $model.text, axis: .vertical).lineLimit(3...10)
      if !model.url.isEmpty {
        Label(model.url, systemImage: "link")
          .font(.footnote).foregroundStyle(.secondary).lineLimit(2)
      }
    }
    if !model.files.isEmpty {
      Section {
        ForEach(Array(model.fileNames.enumerated()), id: \.offset) { _, name in
          Label(name, systemImage: "doc").lineLimit(1).truncationMode(.middle)
        }
      } footer: {
        if let note = model.filesNote { Text(note) }
      }
    }
    if !model.problems.isEmpty {
      Section("Not taken") {
        ForEach(model.problems, id: \.self) { Text($0).font(.footnote) }
      }
    }
    Section {
      TextField("Tags", text: $model.tags)
        #if os(iOS)
          .textInputAutocapitalization(.never)
        #endif
        .autocorrectionDisabled()
    } footer: {
      Text(
        "Separate tags with spaces. The tag of captured notes is added. "
          + "The note is made when you next open Schnipsle.")
    }
  }
}
