#!/bin/bash
# Run from a macOS checkout with the SwiftPM and Rust dependencies installed.
set -euo pipefail
cd "$(dirname "$0")/.."
export MACOSX_DEPLOYMENT_TARGET=15.0
export RUSTUP_TOOLCHAIN="${RUSTUP_TOOLCHAIN:-1.97.1}"
export PATH="$HOME/.cargo/bin:$PATH"
unset FISHMEETING_PARITY_OUTPUT
test -s MacRust/tests/backend.json
tests=(
    swiftRustBackendContract
    missingWordTimesPreservePartialFinalAndValidWords
    malformedDiarizationFallsBackToWholeText
    replayWindowRewindsOnlyUnconfirmedSamplesAndBoundsMemory
    voiceEvidenceSurvivesReorderedIDsAndProviderSplits
    interruptedSenderReplaysInFlightAudioAndTailOnce
    emptyFinalUsesOnlyMatchingSubstantiveDraft
    recoveredDraftNeedsVoiceMatchAndRealNewSpeakerStillGetsANumber
    registeredVoicesAreLocalDurableAndRejectAmbiguity
    voiceLibraryEditsAreAtomicAcrossRelaunches
    projectTermsWinWithoutLeakingNamesOrChangingSharedFile
    projectPathsAreSafeAndBatchMovesRespectConflictsAndSnapshots
    projectVocabularyReachesBothSpeechRequestFormats
    harvestTracksMeetingProjectsAndScopedIgnores
    dictionaryPageSwitchesScopeAndMovesWithoutRetainingSearch
    simultaneousTranscriptionJobsKeepDistinctProjectHotwords
    liveSummaryUsesMeetingProjectAndExcludesOtherProjectNames
    vocabularyPreviewMatchesRequestBudgetWithProjectFirst
    captureWaitsForRecordingHonorsPauseAndStopsWithoutDesktopPreview
    switchingOrLosingWindowNeverStopsAudioOrReusesPriorFrames
    minutesGalleryListsOnlyVisiblePagesInChronologicalOrder
    onlyToolResponsesBoundToTheCurrentTurnCanScheduleReminders
    reminderRollCallRejectsPlansAndNegation
    reminderScopeStrictEvidenceAndCancellation
    reminderLocalMatchesHonorIdentityPrivacyAndTheCurrentMeeting
    reminderControlsDoNotCancelAmbiguousRequestsOrInvokeInactiveTools
    reminderChatWithNoTranscriptOnlyActsOnNativeFunctionCall
    reminderSharesOneWatchAcrossKeywordAndAgentAndRearmsOnlyOnNewSpeech
    voicePreferencesAreIndependentAndKeepPreviousDefaults
    realtimeHonorsSelectionAndRestoresSpeakerPreferenceAfterLowDelay
    configuredAudioRateMatchesPacketsAndReplay
    fileRecognitionSerializesOnlyActiveOptions
    synthesisKeepsTheSelectedVoiceAndUsesVoiceSettings
    speechLinksGoToProjectControlsAndSeparateOfficialDocuments
    slidesOnlyUseEligibleJPEGsAndFillRowsTopToBottom
    nineteenScreenshotsGoInOneMinutesRequest
    onlyRejectedBatchesAreSplitAndAcceptedPagesAreMergedOnce
    oneOversizeCompositeIsRegroupedAndSinglePageRetriesAreBounded
    memoryBudgetPagesWithoutSendingAnyOversizedAttempt
    modelRejectionDoesNotSilentlyDropImagesOrRetryUnrelatedErrors
    responsesAndMessagesUseTheirNativeImageFormats
    HTTPAndStreamLimitRejectionsUseTheSameImageFallback
    agentNamesOnlyUntitledMeetingsOnCommit
    malformedTitleDoesNotBreakMinutesOrOverwritePlaceholder
    mutedCallNeedsStableAudioAndMatchingRoom
    ordinaryBrowserMediaAndLobbiesNeverArm
    browserSiteAndCategoryBoundaries
    briefDropAndIgnoredReconnectDoNotRepeatCalls
    helpersUseTheSameAppAsAudioCapture
    promptCannotSilentlySwitchTargets
    detectionPreferencesAreIndependentAndPersist
    onlyOutputAppsInScopeAreEligibleToReadWindowMetadata
)
filter=$(IFS='|'; echo "${tests[*]}")
if [[ -f Tests/MeetingCompanionTests/RustParityTests.swift ]]; then
    swift test --disable-automatic-resolution --filter "$filter"
else
    echo "Using the saved reference cases from MacRust/tests/backend.json."
fi
cd MacRust
cargo fmt --check
cargo clippy --locked --release --all-targets -- -D warnings
cargo test --locked --release
