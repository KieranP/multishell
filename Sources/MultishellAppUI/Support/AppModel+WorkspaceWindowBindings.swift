import MultishellAppCore
import MultishellCore
import SwiftUI

/// Bindings over the model's own setters, for the toggles and fields the menus
/// and views flip.
extension AppModel {
  var showsAllTerminalsBinding: Binding<Bool> {
    Binding(get: { self.showsAllTerminals }, set: { self.setShowsAllTerminals($0) })
  }

  var debugToolsEnabledBinding: Binding<Bool> {
    Binding(get: { self.areDebugToolsEnabled }, set: { self.setDebugToolsEnabled($0) })
  }

  var debugPausedBinding: Binding<Bool> {
    Binding(get: { self.isDebugPaused }, set: { self.setDebugPaused($0) })
  }

  /// A View menu pane's tick: the panel open on that page.
  func filesPanelBinding(on mode: FilesPanelMode) -> Binding<Bool> {
    Binding(
      get: { self.isFilesPanelShowing(mode) },
      set: { _ in self.toggleFilesPanel(on: mode) },
    )
  }

  func findTextBinding(of targetID: FindTargetID) -> Binding<String> {
    Binding(get: { self.findText(of: targetID) }, set: { self.setFindText($0, of: targetID) })
  }

  /// One part of the Search page's query: its text, a toggle or its paths.
  func textSearchQueryBinding<Value>(
    _ part: WritableKeyPath<TextSearchQuery, Value>,
    of worktreeID: Worktree.ID,
  ) -> Binding<Value> {
    Binding(
      get: { self.textSearchState(of: worktreeID).query[keyPath: part] },
      set: { value in
        var query = self.textSearchState(of: worktreeID).query
        query[keyPath: part] = value
        self.setTextSearchQuery(query, in: worktreeID)
      },
    )
  }
}
