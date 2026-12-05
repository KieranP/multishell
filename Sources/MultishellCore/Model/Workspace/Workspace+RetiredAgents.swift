extension Workspace {
  /// A stored id of a dropped agent raised an install alert every run, so it is
  /// forgotten on load: a tab restores as a plain shell, a preference falls back.
  mutating func forgetRetiredAgents() {
    let retired = AgentCatalogue.retiredIDs
    // A project's flags were written for the agent it ran, and another rejects them.
    for index in projects.indices
    where effectiveAgentID(for: projects[index]).map(retired.contains) == true {
      projects[index].settings.agentFlags = nil
    }
    for index in sessions.indices where sessions[index].agentID.map(retired.contains) == true {
      sessions[index].agentID = nil
      sessions[index].title = ""
    }
    if preferredAgentID.map(retired.contains) == true { preferredAgentID = nil }
    if renameAgentID.map(retired.contains) == true {
      renameAgentID = nil
      renameModel = nil
      renameEffort = nil
    }
    for index in projects.indices
    where projects[index].settings.preferredAgentID.map(retired.contains) == true {
      projects[index].settings.preferredAgentID = nil
    }
  }
}
