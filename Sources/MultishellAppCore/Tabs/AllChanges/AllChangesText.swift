import MultishellCore

/// The All changes tab's words: its bar's count, a fold's label and why a file
/// shows no rows.
public enum AllChangesText {
  public static func fileCount(_ count: Int) -> String {
    t("all-changes.file-count", count)
  }

  public static func foldTitle(_ lines: ClosedRange<Int>) -> String {
    t("all-changes.show-unchanged", lines.count)
  }

  public static func foldLines(_ lines: ClosedRange<Int>) -> String {
    t("all-changes.fold-lines", lines.lowerBound, lines.upperBound)
  }

  public static func notice(_ notice: AllChangesNotice) -> String {
    switch notice {
    case .binary(let bytes): FileTabNoticeText.message(for: .binary(bytes: bytes)) ?? ""
    case .empty: t("all-changes.empty-file")
    case .image: t("all-changes.image")
    case .missing: FileTabNoticeText.message(for: .missing) ?? ""
    case .pastRowCap: t("all-changes.past-row-cap")
    case .reading: t("all-changes.reading")
    case .tooLarge(let bytes): FileTabNoticeText.message(for: .tooLarge(bytes: bytes)) ?? ""
    case .unreadable: FileTabNoticeText.message(for: .unreadable) ?? ""
    }
  }
}
