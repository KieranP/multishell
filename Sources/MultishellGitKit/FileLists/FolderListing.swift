import Darwin

/// One folder's own entries by name, a link counted as a file.
struct FolderListing {
  private(set) var folders: [String] = []
  private(set) var files: [String] = []
  /// A socket, a pipe or a device, which no call copies on its own.
  private(set) var holdsSpecialFile = false

  init?(ofFolderAt path: String) {
    // Not `opendir`, which would follow a link put here since the parent was listed.
    let descriptor = open(path, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)
    guard descriptor >= 0 else { return nil }
    guard let stream = fdopendir(descriptor) else {
      close(descriptor)
      return nil
    }
    defer { closedir(stream) }
    while let entry = readdir(stream) {
      let length = Int(entry.pointee.d_namlen) + 1
      let name = withUnsafePointer(to: &entry.pointee.d_name) { field in
        field.withMemoryRebound(to: CChar.self, capacity: length) { String(cString: $0) }
      }
      guard name != ".", name != ".." else { continue }
      switch Int32(entry.pointee.d_type) {
      case DT_DIR: folders.append(name)
      case DT_REG, DT_LNK, DT_UNKNOWN: files.append(name)
      default: holdsSpecialFile = true
      }
    }
  }

  /// Whether the whole tree under `path` holds more than `limit` entries,
  /// reading no further than it takes to tell.
  static func tree(at path: String, holdsMoreThan limit: Int) -> Bool {
    var left = limit
    var unread = [path]
    while let folder = unread.popLast() {
      guard let listing = Self(ofFolderAt: folder) else { continue }
      left -= listing.folders.count + listing.files.count
      guard left >= 0 else { return true }
      unread += listing.folders.map { "\(folder)/\($0)" }
    }
    return false
  }
}
