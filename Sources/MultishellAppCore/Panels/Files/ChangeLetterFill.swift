import MultishellCore

/// The square behind a Files panel row's change letter: a shade off the panel,
/// or the panel's own ground on the selected row, where the shade met the wash.
public enum ChangeLetterFill {
  public static func colorKey(onSelectedRow isSelected: Bool) -> InterfaceColorKey {
    isSelected ? .background : .fill
  }
}
