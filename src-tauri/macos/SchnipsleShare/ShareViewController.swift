// SPDX-License-Identifier: Apache-2.0
// "Schnipsle" in the Mac's share menu (ADR-0064 rule 9), as on the iPhone: Save
// leaves an entry in the app group's inbox, which the app makes into a note
// when it is next in front. The form and the rest are the iPhone's files in
// src-tauri/gen/apple/SchnipsleShare; scripts/mac-share.sh builds them together.

import AppKit
import SwiftUI

@objc(ShareViewController)
final class ShareViewController: NSViewController {
  override func loadView() {
    let model = ShareModel(
      done: { [weak self] in self?.extensionContext?.completeRequest(returningItems: nil) },
      cancelled: { [weak self] in
        self?.extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
      })
    let form = NSHostingView(rootView: ShareForm(model: model))
    form.frame.size = form.fittingSize
    view = form
    preferredContentSize = form.fittingSize
    let items = (extensionContext?.inputItems ?? []).compactMap { $0 as? NSExtensionItem }
    Task { await model.load(items) }
  }
}
