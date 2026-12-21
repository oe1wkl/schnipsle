// SPDX-License-Identifier: Apache-2.0
// "Schnipsle" in the share sheet of other apps (ADR-0064 rule 9). It runs apart
// from the app and does not touch the vault: Save leaves an entry in the app
// group's inbox, which the app makes into a note when it is next in front.

import SwiftUI
import UIKit

final class ShareViewController: UIViewController {
  override func viewDidLoad() {
    super.viewDidLoad()
    // Only Cancel and Save close the form, so a swipe does not drop what was typed.
    isModalInPresentation = true
    let model = ShareModel(
      done: { [weak self] in self?.extensionContext?.completeRequest(returningItems: nil) },
      cancelled: { [weak self] in
        self?.extensionContext?.cancelRequest(withError: CocoaError(.userCancelled))
      })
    let form = UIHostingController(rootView: ShareForm(model: model))
    addChild(form)
    form.view.frame = view.bounds
    form.view.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    view.addSubview(form.view)
    form.didMove(toParent: self)
    let items = (extensionContext?.inputItems ?? []).compactMap { $0 as? NSExtensionItem }
    Task { await model.load(items) }
  }
}
