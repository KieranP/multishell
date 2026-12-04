import Foundation

/// A command's usage text read as the forms it takes and the paragraphs that
/// explain them, so its help lists every form before the details.
struct CommandHelp {
  /// Forms written one after another, sharing the paragraph below them.
  struct Block {
    /// Each form's lines: its usage line, then the lines continuing it.
    var forms: [[String]] = []
    var prose: [String] = []
  }

  private static let formPrefix = "usage: "
  /// A form's continuation lines up under its words; prose sits at 4.
  private static let continuationIndent = 10

  private(set) var blocks: [Block] = []
  /// Lines at the margin after the forms, which no one form owns.
  private var notes: [String] = []

  /// Every form, each line indented as a list's.
  var synopsis: [String] {
    blocks.flatMap(\.forms).flatMap { form in form.map { "  " + $0 } }
  }

  init(_ text: String) {
    var continuesForm = false
    for line in text.components(separatedBy: "\n") {
      if line.hasPrefix(Self.formPrefix) {
        if blocks.last.map({ !$0.prose.isEmpty }) ?? true { blocks.append(Block()) }
        blocks[blocks.count - 1].forms.append([String(line.dropFirst(Self.formPrefix.count))])
        continuesForm = true
      } else if line.trimmingCharacters(in: .whitespaces).isEmpty {
        continuesForm = false
      } else if continuesForm, line.prefix(while: { $0 == " " }).count >= Self.continuationIndent {
        let shifted = String(line.dropFirst(Self.formPrefix.count))
        blocks[blocks.count - 1].forms[blocks[blocks.count - 1].forms.count - 1].append(shifted)
      } else if line.hasPrefix(" "), !blocks.isEmpty, notes.isEmpty {
        blocks[blocks.count - 1].prose.append(line)
        continuesForm = false
      } else {
        notes.append(line)
        continuesForm = false
      }
    }
  }

  /// One block is its own synopsis, so it goes under Usage alone.
  func rendered(title: String, summary: String?, style: TextStyle) -> String {
    let heading = style.bold(title) + (summary.map { ": " + $0 } ?? "")
    var sections = [heading]
    let details = blocks.map { block in
      let forms = block.forms.flatMap { form in form.map { "  " + style.bold($0) } }
      return (forms + block.prose.map { "  " + $0 }).joined(separator: "\n")
    }
    if details.count == 1 {
      sections.append(style.bold("Usage") + "\n" + details[0])
    } else if !details.isEmpty {
      sections.append(([style.bold("Usage")] + synopsis).joined(separator: "\n"))
      sections.append(style.bold("Details") + "\n" + details.joined(separator: "\n\n"))
    }
    if !notes.isEmpty { sections.append(notes.joined(separator: "\n")) }
    return sections.joined(separator: "\n\n") + "\n"
  }
}
