import Foundation
import SherpaOnnx
import Synchronization

/// Scope is one LiveReplayArchive (one meeting). No embeddings are written to disk.
/// A provider ID is meaningful only on the socket where it was received.
final class LiveSpeakerResolver: Sendable {
  /// Aggregate outcomes only. No names, raw provider IDs or voice features.
  struct Counts: Codable, Equatable, Sendable {
    var created = 0
    var matchedByVoice = 0
    var reusedOnSocket = 0
    var uncertain = 0
  }

  struct Channel {
    fileprivate(set) var counts = Counts()
    fileprivate var mapping: [String: String] = [:]
    fileprivate var resumed: Bool?
  }

  struct Profiles {
    private var next = 0
    private var samples: [String: [[Float]]] = [:]

    mutating func resolve(_ id: String, embedding: [Float]?, channel: inout Channel) -> String? {
      if channel.resumed == nil { channel.resumed = next > 0 }
      let existing = channel.mapping[id]
      guard let vector = embedding, !vector.isEmpty else {
        if let existing {
          channel.counts.reusedOnSocket += 1
          return existing
        }
        // Short interjections after reconnect cannot establish a new identity.
        if channel.resumed == true || id.isEmpty {
          channel.counts.uncertain += 1
          return nil
        }
        return allocate(id, channel: &channel)
      }

      var scores: [(String, Float)] = []
      for (label, refs) in samples {
        var best: Float = -1
        for ref in refs where ref.count == vector.count {
          var dot: Float = 0
          for i in ref.indices { dot += ref[i] * vector[i] }
          best = max(best, dot)
        }
        scores.append((label, best))
      }
      scores.sort { $0.1 > $1.1 }
      let winner = scores.first
      let margin = (winner?.1 ?? 0) - (scores.dropFirst().first?.1 ?? 0)
      let label: String
      // Overriding an existing local assignment requires stronger evidence
      // than matching a new socket ID. Never use the number itself across sockets.
      let threshold: Float = channel.resumed == true && existing == nil ? 0.49 : 0.65
      if let winner, winner.1 >= threshold, margin >= 0.10 {
        channel.counts.matchedByVoice += 1
        label = winner.0
      } else if let existing {
        channel.counts.reusedOnSocket += 1
        label = existing
      } else if id.isEmpty {
        // An empty provider result recovered from the partial has no ID.
        // It may match an existing voice but must never create a new speaker.
        channel.counts.uncertain += 1
        return nil
      } else if channel.resumed == true, let winner, winner.1 >= 0.33 {
        // Ambiguous: wait for a better sample rather than assigning a real name.
        channel.counts.uncertain += 1
        return nil
      } else {
        label = allocate(id, channel: &channel)
      }
      if !id.isEmpty { channel.mapping[id] = label }
      // Keep a few independent exemplars; never train on a questionable association.
      if samples[label] == nil || (winner?.0 == label && (winner?.1 ?? 0) >= 0.55 && margin >= 0.12) {
        if samples[label, default: []].count < 16 { samples[label, default: []].append(vector) }
      }
      return label
    }

    private mutating func allocate(_ id: String, channel: inout Channel) -> String {
      channel.counts.created += 1
      next += 1
      let label = "说话人 \(next)"
      channel.mapping[id] = label
      return label
    }
  }

  static let modelName = "3dspeaker_speech_eres2netv2_sv_zh-cn_16k-common"
  private struct State {
    var profiles = Profiles()
    var loaded = false
    var extractor: SherpaOnnxSpeakerEmbeddingExtractorWrapper?

    mutating func embedding(_ pcm: Data, rate: Int, model: URL?) -> [Float]? {
      guard let model, pcm.count >= 3 * rate else { return nil }
      if !loaded {
        loaded = true
        var cfg = sherpaOnnxSpeakerEmbeddingExtractorConfig(model: model.path, numThreads: 1)
        let candidate = SherpaOnnxSpeakerEmbeddingExtractorWrapper(config: &cfg)
        if candidate.impl != nil { extractor = candidate }
      }
      guard let extractor else { return nil }
      let audio = pcm.withUnsafeBytes { $0.bindMemory(to: Int16.self).map { Float($0) / 32768 } }
      guard audio.reduce(Float(0), { $0 + $1 * $1 }) > Float(audio.count) * 0.000001 else { return nil }
      let stream = extractor.createStream()
      guard stream.impl != nil else { return nil }
      stream.acceptWaveform(samples: audio, sampleRate: rate)
      stream.inputFinished()
      let v = extractor.compute(stream: stream)
      let length = sqrt(v.reduce(Float.zero) { $0 + $1 * $1 })
      guard length.isFinite, length > 0 else { return nil }
      return v.map { $0 / length }
    }
  }

  private let model: URL?
  private let state = Mutex(State())

  init(model: URL? = Bundle.main.url(forResource: LiveSpeakerResolver.modelName, withExtension: "onnx")) {
    self.model = model
  }

  func resolve(_ id: String, pcm: Data, rate: Int, channel: inout Channel) -> String? {
    state.withLock { state in
      let embedding = state.embedding(pcm, rate: rate, model: model)
      return state.profiles.resolve(id, embedding: embedding, channel: &channel)
    }
  }
}
