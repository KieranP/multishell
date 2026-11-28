import SwiftUI

struct InfoLabel: View {
  private static let inlineSpacing: CGFloat = 4
  nonisolated private static let sectionHeaderSpacing: CGFloat = 6

  let label: String
  let info: String
  private let isSectionHeader: Bool

  var body: some View {
    if isSectionHeader {
      // An overlay, so the (i), taller than a group's title, does not push its card down.
      Text(label)
        .overlay(alignment: .trailing) {
          InfoButton(info)
            .alignmentGuide(.trailing) { $0[.leading] - Self.sectionHeaderSpacing }
        }
    } else {
      HStack(spacing: Self.inlineSpacing) {
        Text(label)
        InfoButton(info)
      }
    }
  }

  init(_ label: String, info: String) {
    self.init(label, info: info, isSectionHeader: false)
  }

  init(sectionHeader label: String, info: String) {
    self.init(label, info: info, isSectionHeader: true)
  }

  private init(_ label: String, info: String, isSectionHeader: Bool) {
    self.label = label
    self.info = info
    self.isSectionHeader = isSectionHeader
  }
}
