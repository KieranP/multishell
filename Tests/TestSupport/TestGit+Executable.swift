import Foundation

extension TestGit {
  private static let systemGit = URL(fileURLWithPath: "/usr/bin/git")

  /// The developer directory's own git rather than PATH's: `/usr/bin/git` is an xcrun
  /// shim and Homebrew's starts slower, about 9 ms a call against 5 for this one.
  public static let executable: URL = {
    let process = Process()
    let pipe = Pipe()
    process.executableURL = URL(fileURLWithPath: "/usr/bin/xcrun")
    process.arguments = ["--find", "git"]
    process.standardOutput = pipe
    process.standardError = FileHandle.nullDevice
    guard (try? process.run()) != nil else { return systemGit }
    let output = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
    process.waitUntilExit()
    let path = output.trimmingCharacters(in: .whitespacesAndNewlines)
    guard process.terminationStatus == 0, FileManager.default.isExecutableFile(atPath: path)
    else { return systemGit }
    return URL(fileURLWithPath: path)
  }()
}
