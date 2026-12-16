import Foundation

/// PCM offsets are counted in samples within a contiguous capture period.
/// Keep unfinalized speech across sockets, including a packet whose send failed.
struct DoubaoAudioWindow {
  let origin: Double
  let rate: Int
  private var pcm = Data()
  private(set) var first = 0
  private(set) var cursor = 0
  private(set) var highWater = 0
  private var end: Int { first + pcm.count / 2 }
  var available: Int { end - cursor }
  var nextTime: Double { origin + Double(cursor) / Double(rate) }
  var replayMS: Int { max(0, highWater - cursor) * 1000 / rate }

  init(origin: Double, rate: Int) {
    self.origin = origin
    self.rate = rate
  }

  /// Only an overflow of audio not sent yet is a known loss. A long, quiet
  /// connection may roll through the full window without any final sentences.
  mutating func append(_ data: Data) -> Bool {
    pcm.append(data)
    let floor = max(first, end - rate * 60)
    let lost = floor > cursor
    cursor = max(cursor, floor)
    discard(before: floor)
    return lost
  }

  mutating func acknowledge(through time: Double) {
    guard time.isFinite, time >= origin else { return }
    let target = min(Double(cursor), (time - origin) * Double(rate))
    discard(before: Int(target.rounded()))
  }

  private mutating func discard(before sample: Int) {
    guard sample > first else { return }
    pcm.removeFirst((sample - first) * 2)
    first = sample
  }

  mutating func rewind() { cursor = first }

  func packet(allowTail: Bool) -> Data? {
    let samples = rate * 80 / 1000
    guard available >= samples || (allowTail && available > 0) else { return nil }
    let index = pcm.startIndex + 2 * (cursor - first)
    return pcm.subdata(in: index..<(index + 2 * min(samples, available)))
  }

  mutating func sent(_ packet: Data) {
    cursor += packet.count / 2
    highWater = max(highWater, cursor)
  }
}
