// SPDX-License-Identifier: Apache-2.0
// What a tag is (docs/format.md §5.3), so that the form can refuse a word that
// is none. The app decides in the end (`schnipsle_core::tags`).

import Foundation

enum TagNames {
  /// The first word in `typed` that is not a tag, without its `#`.
  static func firstWrong(in typed: String) -> String? {
    typed
      .split { $0 == "," || $0.isWhitespace }
      .map { $0.hasPrefix("#") ? String($0.dropFirst()) : String($0) }
      .first { !$0.isEmpty && !isTag($0) }
  }

  static func isTag(_ word: String) -> Bool {
    let name = word.precomposedStringWithCanonicalMapping
    // Levels are separated by one `/`, and a tag does not end with `-`.
    let levels = name.unicodeScalars.split(separator: "/", omittingEmptySubsequences: false)
    guard levels.allSatisfy({ !$0.isEmpty && $0.allSatisfy(isTagCharacter) }),
      !name.hasSuffix("-"),
      name.unicodeScalars.contains(where: { $0.properties.isAlphabetic })
    else { return false }
    return !isHexColour(name)
  }

  private static func isTagCharacter(_ c: Unicode.Scalar) -> Bool {
    if c == "_" || c == "-" || c.properties.isAlphabetic { return true }
    switch c.properties.generalCategory {
    case .decimalNumber, .letterNumber, .otherNumber: return true
    default: return false
    }
  }

  /// `#00f` and `#a0b1c2` are colours, not tags.
  private static func isHexColour(_ name: String) -> Bool {
    let bytes = Array(name.utf8)
    let isDigit = { (b: UInt8) in (48...57).contains(b) }
    return (bytes.count == 3 || bytes.count == 6)
      && bytes.allSatisfy { isDigit($0) || (65...70).contains($0) || (97...102).contains($0) }
      && bytes.contains(where: isDigit)
  }
}
