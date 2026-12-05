import Testing

@testable import MultishellAppCore

@Suite
struct SplitDragTests {
  private func move(
    _ drag: inout SplitDrag<String>,
    by translation: Double,
    over weights: [Double],
    of split: String = "only",
  ) {
    drag.move(
      dividerAfter: 0,
      by: translation,
      over: weights,
      of: split,
      available: 600,
      minimumPane: 80,
    )
  }

  @Test func anUntouchedDragShowsTheModelsWeightsAndHandsNothingBack() {
    var drag = SplitDrag<String>()
    #expect(drag.shown(over: [1, 1, 1], of: "only") == [1, 1, 1])
    #expect(drag.end(over: [1, 1, 1]) == nil)
  }

  @Test func eachMoveIsMeasuredFromTheWeightsTheDragBeganWith() {
    var drag = SplitDrag<String>()
    move(&drag, by: 100, over: [1, 1, 1])
    #expect(drag.shown(over: [1, 1, 1], of: "only") == [1.5, 0.5, 1])
    move(&drag, by: 50, over: [1, 1, 1])
    #expect(
      drag.shown(over: [1, 1, 1], of: "only") == [1.25, 0.75, 1],
      "50 from the start, not from 1.5",
    )
  }

  @Test func aPaneClosedMidDragIsMeasuredFromTheSplitThatIsLeft() {
    var drag = SplitDrag<String>()
    move(&drag, by: 100, over: [1, 1, 1])

    drag.forgetShownWeights()
    move(&drag, by: 100, over: [1, 1])

    #expect(drag.shown(over: [1, 1], of: "only").count == 2)
    #expect(drag.end(over: [1, 1])?.count == 2)
  }

  @Test func theEndHandsBackWhatTheDragMovedOnceAndStartsOver() {
    var drag = SplitDrag<String>()
    move(&drag, by: 100, over: [1, 1, 1])
    #expect(drag.end(over: [1, 1, 1]) == [1.5, 0.5, 1])
    #expect(drag.shown(over: [1, 1, 1], of: "only") == [1, 1, 1])
    #expect(drag.end(over: [1, 1, 1]) == nil)
  }

  @Test func aDragThatEndsWhereItBeganHandsNothingBack() {
    var drag = SplitDrag<String>()
    move(&drag, by: 100, over: [1, 1, 1])
    move(&drag, by: 0, over: [1, 1, 1])
    #expect(drag.end(over: [1, 1, 1]) == nil)
  }

  @Test func aDragCarriedOntoAnotherSplitOfAsManyPanesIsMeasuredFromThatSplit() {
    var drag = SplitDrag<String>()
    move(&drag, by: 100, over: [1, 1], of: "left")

    drag.forgetShownWeights()
    move(&drag, by: 100, over: [3, 1], of: "right")

    var begunThere = SplitDrag<String>()
    move(&begunThere, by: 100, over: [3, 1], of: "right")
    #expect(
      drag.shown(over: [3, 1], of: "right") == begunThere.shown(over: [3, 1], of: "right")
    )
  }

  @Test func aDragThatNeverEndedLeavesTheNextSplitItsOwnWeights() {
    var drag = SplitDrag<String>()
    move(&drag, by: 100, over: [1, 1], of: "rows")

    move(&drag, by: 0, over: [3, 1], of: "columns")

    #expect(drag.end(over: [3, 1]) == nil)
  }

  @Test func aDragLeftUnendedShowsNothingOverTheSplitThatTookItsPlace() {
    var drag = SplitDrag<String>()
    move(&drag, by: 100, over: [1, 1], of: "first worktree's groups")

    #expect(drag.shown(over: [1, 1], of: "second worktree's groups") == [1, 1])
  }

  @Test func newWeightsFromTheModelReplaceWhatTheDragShowedButNotWhereItBegan() {
    var drag = SplitDrag<String>()
    move(&drag, by: 100, over: [1, 1, 1])
    drag.forgetShownWeights()
    #expect(drag.shown(over: [2, 1, 1], of: "only") == [2, 1, 1])
    move(&drag, by: 50, over: [2, 1, 1])
    #expect(drag.shown(over: [2, 1, 1], of: "only") == [1.25, 0.75, 1])
  }
}
