import AppKit
import Combine
import FishMeetingCore
import ImageIO
import SwiftUI

/// Both entry points use the same filtered index as the meeting assistant. Re-read
/// on opening so a previously hidden or excluded page cannot reappear from a cache.
struct MeetingSlidesButton: View {
  let directory: URL
  var excluded: [ExcludedRange] = []
  var compact = false
  var asTab = false
  @State private var count = 0
  @State private var presenting = false
  @State private var revision = 0

  private struct Refresh: Equatable {
    let directory: URL
    let excluded: [ExcludedRange]
    let revision: Int
  }

  var body: some View {
    HStack(spacing: 0) {
      if count > 0 && asTab {
        Button("截图  \(count)") { presenting = true }
          .font(.system(size: 14, weight: .semibold)).buttonStyle(.plain)
          .runtimeAccessibilityIdentifier("meeting.screenshots")
      } else if count > 0 {
        Button { presenting = true } label: {
          Label("截图 \(count)", systemImage: "photo.on.rectangle")
            .monospacedDigit().fixedSize()
        }
        .buttonStyle(.v1Outline)
        .controlSize(compact ? .small : .regular)
        .help("按时间查看本场截图")
        .runtimeAccessibilityIdentifier("meeting.screenshots")
      }
    }
    .fixedSize()
    .onReceive(MeetingPicture.shared.slidesDidChange) { folder in
      if folder == directory { revision += 1 }
    }
    .onChange(of: directory) { _, _ in presenting = false; count = 0 }
    .task(id: Refresh(directory: directory, excluded: excluded, revision: revision)) {
      let total = await Task.detached(priority: .utility) { [directory] in
        AssistantSlide.list(directory).count
      }.value
      if !Task.isCancelled { count = total }
    }
    .sheet(isPresented: $presenting) {
      MeetingSlideGallery(directory: directory, revision: revision, startAtLatest: compact)
    }
  }
}

struct MeetingSlideGallery: View {
  let directory: URL
  let revision: Int
  let startAtLatest: Bool
  var preferredID: Int? = nil
  @Environment(\.dismiss) private var dismiss
  @State private var pages: [AssistantSlide] = []
  @State private var selectedID: Int?
  @State private var loading = true
  private var index: Int { pages.firstIndex { $0.id == selectedID } ?? 0 }

  private func move(_ offset: Int) {
    let target = index + offset
    if pages.indices.contains(target) { selectedID = pages[target].id }
  }

  var body: some View {
    VStack(spacing: 14) {
      HStack(spacing: 12) {
        Text("会议截图").font(.title3.weight(.semibold))
        if !pages.isEmpty {
          Text("\(index + 1) / \(pages.count)").monospacedDigit().foregroundStyle(.secondary)
        }
        Spacer()
        Button {
          NSWorkspace.shared.open(MeetingSlides.directory(directory))
        } label: {
          Label("在访达中打开", systemImage: "folder")
        }.buttonStyle(.borderless).disabled(pages.isEmpty)
        Button("完成") { dismiss() }.buttonStyle(.v1Outline).keyboardShortcut(.cancelAction)
      }
      if loading {
        Spacer()
        ProgressView()
        Spacer()
      } else if pages.isEmpty {
        ContentUnavailableView("暂无可查看的截图", systemImage: "photo.on.rectangle")
      } else {
        let selected = pages[index]
        ZStack {
          RoundedRectangle(cornerRadius: 12).fill(Tokens.V1.Color.paper2)
          MeetingSlideImage(url: selected.url, size: 1800)
        }
        .clipShape(RoundedRectangle(cornerRadius: 12))
        .accessibilityLabel("会议截图，\(selected.label)")
        HStack(spacing: 20) {
          Button { move(-1) } label: { Image(systemName: "chevron.left") }
            .keyboardShortcut(.leftArrow, modifiers: []).disabled(index == 0)
            .accessibilityLabel("上一张")
          Text(selected.label).monospacedDigit().fontWeight(.medium)
          Button { move(1) } label: { Image(systemName: "chevron.right") }
            .keyboardShortcut(.rightArrow, modifiers: []).disabled(index + 1 == pages.count)
            .accessibilityLabel("下一张")
        }.buttonStyle(.borderless)
        ScrollViewReader { proxy in
          ScrollView(.horizontal) {
            LazyHStack(spacing: 10) {
              ForEach(pages) { page in
                let current = selected.id == page.id
                Button { selectedID = page.id } label: {
                  VStack(spacing: 5) {
                    MeetingSlideImage(url: page.url, size: 208)
                      .frame(width: 100, height: 58)
                      .background(Tokens.V1.Color.paper2)
                      .clipShape(RoundedRectangle(cornerRadius: 7))
                      .overlay(RoundedRectangle(cornerRadius: 7)
                        .strokeBorder(current ? Tokens.V1.Color.accent : .clear, lineWidth: 2))
                    Text(page.label).font(.caption.monospacedDigit())
                      .foregroundStyle(current ? Tokens.V1.Color.accent : Tokens.V1.Color.ink3)
                  }
                }
                .buttonStyle(.plain)
                .accessibilityAddTraits(current ? .isSelected : [])
                .id(page.id)
              }
            }
          }.scrollIndicators(.hidden)
            .frame(height: 84)
            .onChange(of: selected.id, initial: true) { _, id in proxy.scrollTo(id, anchor: .center) }
        }
      }
    }
    .padding(20).frame(width: 780, height: 558)
    .background(Tokens.V1.Color.paper)
    .task(id: revision) {
      let result = await Task.detached(priority: .utility) { [directory] in
        AssistantSlide.list(directory)
      }.value
      guard !Task.isCancelled else { return }
      if !result.contains(where: { $0.id == selectedID }) {
        selectedID = result.first(where: { $0.id == preferredID })?.id
          ?? (startAtLatest ? result.last?.id : result.first?.id)
      }
      pages = result
      loading = false
    }
  }
}

private struct MeetingSlideImage: View {
  let url: URL
  let size: Int
  @State private var image: CGImage?

  var body: some View {
    Group {
      if let image {
        Image(decorative: image, scale: 1).resizable().scaledToFit()
      } else {
        Image(systemName: "photo").foregroundStyle(.secondary)
      }
    }
    .task(id: url) {
      image = nil
      let result = await slideThumbnail(url, size: size)
      if !Task.isCancelled { image = result }
    }
  }
}

func slideThumbnail(_ file: URL, size: Int) async -> CGImage? {
  await Task.detached(priority: .utility) {
    guard let source = CGImageSourceCreateWithURL(file as CFURL, nil) else { return nil as CGImage? }
    return CGImageSourceCreateThumbnailAtIndex(source, 0, [
      kCGImageSourceCreateThumbnailFromImageAlways: true, kCGImageSourceThumbnailMaxPixelSize: size,
      kCGImageSourceCreateThumbnailWithTransform: true
    ] as CFDictionary)
  }.value
}
