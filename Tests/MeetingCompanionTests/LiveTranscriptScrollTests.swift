import Foundation
import Testing
@testable import FishMeetingCore
@testable import FishMeetingUI

@Test @MainActor func liveScrollBurstIsCoalescedAndCorrectionIsBounded() async throws {
  let viewport = LiveTranscriptViewport()
  var calls: [(Int, Bool, Bool)] = []
  for n in 0..<80 {
    viewport.schedule(restoreReading: n == 0) { restore, correcting in
      calls.append((n, restore, correcting))
      return true
    }
  }
  for _ in 0..<200 where calls.count < 2 { try await Task.sleep(for: .milliseconds(10)) }
  try await Task.sleep(for: .milliseconds(100))
  #expect(calls.map(\.0) == [79, 79])
  #expect(calls.map(\.1) == [true, false])
  #expect(calls.map(\.2) == [false, true])
}

@Test @MainActor func liveScrollGestureAndClosingCancelPendingCorrections() async throws {
  let viewport = LiveTranscriptViewport()
  var count = 0
  viewport.schedule(restoreReading: false) { _, _ in
    count += 1
    viewport.cancel()
    viewport.scrolling = true
    return true
  }
  for _ in 0..<200 where count == 0 { try await Task.sleep(for: .milliseconds(10)) }
  viewport.schedule(restoreReading: true) { _, _ in count += 1; return true }
  try await Task.sleep(for: .milliseconds(125))
  #expect(count == 1)
  viewport.scrolling = false
  viewport.schedule(restoreReading: true) { _, _ in count += 1; return true }
  viewport.cancel()
  try await Task.sleep(for: .milliseconds(85))
  #expect(count == 1)
}

@Test @MainActor func liveScrollJumpDoesNotRestartFollowingWhileReading() async throws {
  let viewport = LiveTranscriptViewport()
  var state = LiveTranscriptPresentationState(isExpanded: true)
  let id = try #require(LiveTranscriptRowID.rows(for: [
    TranscriptSegment(t0: 17,t1: 18,text: "测试",isFinal: true,source: .others)
  ]).first)
  state.show(at: id.t0)
  let request = try #require(state.pendingJump)
  var count = 0
  viewport.schedule(restoreReading: false) { _, _ in
    count += 1
    state.consumeJump(request, row: id)
    return false
  }
  for _ in 0..<200 where count == 0 { try await Task.sleep(for: .milliseconds(10)) }
  try await Task.sleep(for: .milliseconds(100))
  #expect(count == 1)
  #expect(state.readingAnchor == id && !state.isFollowing)
  state.togglePin()
  #expect(state.readingAnchor == id && !state.isFollowing)
  state.returnToLatest()
  #expect(state.isFollowing && state.readingAnchor == nil)
}
