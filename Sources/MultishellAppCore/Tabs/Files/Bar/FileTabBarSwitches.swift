/// Which switches a file tab's bar offers, on the bar or in its view menu alike.
public struct FileTabBarSwitches {
  public let offersChangeScope: Bool
  public let offersLayout: Bool
  public let offersRendering: Bool

  public var offersAny: Bool { offersChangeScope || offersLayout || offersRendering }
}
