import MultishellCore

/// Which branches have already landed on their project's default branch.
extension WorktreeCoordinator {
  /// Whether each of `branches` has landed and what each read cost, in
  /// merged-branch.md's order of reads. A nil verdict or none keeps what it had.
  public func readMerges(
    of branches: [String],
    in project: Project,
    inputs: MergeInputs,
  ) async -> [String: MergeReading] {
    guard !branches.isEmpty else { return [:] }
    // A read that failed is not an answer. Taken as one, every branch would
    // be recorded as unmerged and stay that way until it next moved.
    guard let merged = await git.mergedBranches(into: inputs.defaultBranch.fullName, in: project)
    else {
      return [:]
    }

    let readings = await branches.mapConcurrentlyUnordered(
      width: SharedReadState.maximumConcurrentReads
    ) { branch -> (String, MergeReading)? in
      let slots = git.readState.mergeSlots
      guard (try? await slots.take()) != nil else { return nil }
      defer { slots.give() }
      let started = ContinuousClock.now
      let state = await verdict(for: branch, merged: merged, inputs: inputs, in: project)
      return (branch, MergeReading(state: state, duration: started.duration(to: .now)))
    }
    return Dictionary(readings.compactMap(\.self), uniquingKeysWith: { _, last in last })
  }

  /// `nil` where a read failed, so no verdict is reached rather than a wrong
  /// one recorded.
  private func verdict(
    for branch: String,
    merged: Set<String>,
    inputs: MergeInputs,
    in project: Project,
  ) async -> WorktreeMergeState? {
    let baseRef = inputs.defaultBranch.fullName
    let baseShortName = inputs.defaultBranch.shortName
    if merged.contains(branch) {
      // A branch the base can reach has landed or never left, the reflog
      // separating them.
      guard let hasWork = await git.hasWorkOfItsOwn(branch, in: project) else { return nil }
      return hasWork ? .merged(.ancestor, into: baseShortName) : .unmerged
    }
    guard let equivalent = await git.isPatchEquivalent(branch, against: baseRef, in: project)
    else { return nil }
    if equivalent { return .merged(.patchEquivalent, into: baseShortName) }

    // A gone upstream is not enough alone; see Docs/design/merged-branch.md.
    // `branch.<name>` config outlives its branch.
    guard inputs.upstreamIsGone(branch) else { return .unmerged }
    guard let behind = await git.isBehind(branch, of: baseRef, in: project) else { return nil }
    guard behind else { return .unmerged }
    guard let landed = await git.changesAreOnBase(branch, against: baseRef, in: project)
    else { return nil }
    return landed ? .merged(.upstreamGone, into: baseShortName) : .unmerged
  }
}
