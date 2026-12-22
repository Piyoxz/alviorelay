
class AlvioDemoApp {
  constructor() {
    this.ws = null;
    this.localStream = null;
    this.screenStream = null;
    this.isAudioMuted = false;
    this.isVideoOff = false;
    this.isScreenSharing = false;
    this.isConnected = false;
    this.isInRoom = false;
    this.isDemoMode = false;
    this.peers = new Map();
    this.selfPeerId = 'local-peer-' + Math.random().toString(36).substring(2, 8);

    this.initDOMElements();
    this.bindEvents();
    this.initLocalMedia();
    this.startStatsTimer();
  }

  initDOMElements() {
    this.statusDot = document.getElementById('statusDot');
    this.statusLabel = document.getElementById('statusLabel');
    this.displayRoomName = document.getElementById('displayRoomName');
    this.peerCountText = document.getElementById('peerCountText');

    this.serverUrlInput = document.getElementById('serverUrlInput');
    this.roomIdInput = document.getElementById('roomIdInput');
    this.peerNameInput = document.getElementById('peerNameInput');
    this.joinRoomBtn = document.getElementById('joinRoomBtn');

    this.videoGrid = document.getElementById('videoGrid');
    this.localTile = document.getElementById('localTile');
    this.localVideo = document.getElementById('localVideo');
    this.localAvatar = document.getElementById('localAvatar');
    this.localInitials = document.getElementById('localInitials');
    this.localTileName = document.getElementById('localTileName');
    this.localMicIndicator = document.getElementById('localMicIndicator');

    this.toggleMicBtn = document.getElementById('toggleMicBtn');
    this.toggleCamBtn = document.getElementById('toggleCamBtn');
    this.shareScreenBtn = document.getElementById('shareScreenBtn');
    this.toggleChatBtn = document.getElementById('toggleChatBtn');
    this.leaveBtn = document.getElementById('leaveBtn');

    this.toggleFxBtn = document.getElementById('toggleFxBtn');
    this.fxPopover = document.getElementById('fxPopover');
    this.fxEngineBadge = document.getElementById('fxEngineBadge');
    this.fxModeButtons = document.querySelectorAll('#fxModeGrid .fx-chip');
    this.lowLightToggle = document.getElementById('lowLightToggle');
    this.customBgInput = document.getElementById('customBgInput');

    this.toggleAudioStudioBtn = document.getElementById('toggleAudioStudioBtn');
    this.audioStudioPopover = document.getElementById('audioStudioPopover');
    this.audioEngineBadge = document.getElementById('audioEngineBadge');
    this.audioStudioToggle = document.getElementById('audioStudioToggle');
    this.audioPresetButtons = document.querySelectorAll('#audioPresetGrid .fx-chip');
    this.audioVuFill = document.getElementById('audioVuFill');
    this.audioVadBadge = document.getElementById('audioVadBadge');

    this.toggleCcBtn = document.getElementById('toggleCcBtn');
    this.captionsPopover = document.getElementById('captionsPopover');
    this.ccEngineBadge = document.getElementById('ccEngineBadge');
    this.ccEnabledToggle = document.getElementById('ccEnabledToggle');
    this.ccLangSelect = document.getElementById('ccLangSelect');
    this.ccSizeButtons = document.querySelectorAll('#ccSizeGrid .fx-chip');
    this.ccTranscriptList = document.getElementById('ccTranscriptList');
    this.exportSrtBtn = document.getElementById('exportSrtBtn');
    this.exportTxtBtn = document.getElementById('exportTxtBtn');
    this.captionOverlay = document.getElementById('captionOverlay');
    this.captionSpeaker = document.getElementById('captionSpeaker');
    this.captionLangBadge = document.getElementById('captionLangBadge');
    this.captionText = document.getElementById('captionText');

    this.toggleReactionsBtn = document.getElementById('toggleReactionsBtn');
    this.reactionsPopover = document.getElementById('reactionsPopover');
    this.reactionPickerButtons = document.querySelectorAll('#reactionPicker .reaction-btn');
    this.raiseHandBtn = document.getElementById('raiseHandBtn');
    this.reactionStage = document.getElementById('reactionStage');
    this.toggleRecordBtn = document.getElementById('toggleRecordBtn');
    this.recordPopover = document.getElementById('recordPopover');
    this.recEngineBadge = document.getElementById('recEngineBadge');
    this.recFormatSelect = document.getElementById('recFormatSelect');
    this.recLayoutSelect = document.getElementById('recLayoutSelect');
    this.recRtmpUrlRow = document.getElementById('recRtmpUrlRow');
    this.recRtmpUrlInput = document.getElementById('recRtmpUrlInput');
    this.recordActionBtn = document.getElementById('recordActionBtn');

    this.togglePollsBtn = document.getElementById('togglePollsBtn');
    this.pollsPopover = document.getElementById('pollsPopover');
    this.pollCountBadge = document.getElementById('pollCountBadge');
    this.pollQuestionInput = document.getElementById('pollQuestionInput');
    this.pollOptionsInput = document.getElementById('pollOptionsInput');
    this.createPollBtn = document.getElementById('createPollBtn');
    this.pollsList = document.getElementById('pollsList');

    this.pinnedBanner = document.getElementById('pinnedBanner');
    this.pinnedText = document.getElementById('pinnedText');
    this.unpinMsgBtn = document.getElementById('unpinMsgBtn');

    this.toggleHostBtn = document.getElementById('toggleHostBtn');
    this.hostPopover = document.getElementById('hostPopover');
    this.hostRoleBadge = document.getElementById('hostRoleBadge');
    this.hostLockToggle = document.getElementById('hostLockToggle');
    this.hostLobbyToggle = document.getElementById('hostLobbyToggle');
    this.lobbyWaitingList = document.getElementById('lobbyWaitingList');
    this.breakoutNamesInput = document.getElementById('breakoutNamesInput');
    this.createBreakoutBtn = document.getElementById('createBreakoutBtn');
    this.breakoutList = document.getElementById('breakoutList');
    this.breakoutBroadcastInput = document.getElementById('breakoutBroadcastInput');
    this.broadcastBreakoutBtn = document.getElementById('broadcastBreakoutBtn');
    this.closeBreakoutsBtn = document.getElementById('closeBreakoutsBtn');

    this.toggleWhiteboardBtn = document.getElementById('toggleWhiteboardBtn');
    this.whiteboardModal = document.getElementById('whiteboardModal');
    this.closeWhiteboardBtn = document.getElementById('closeWhiteboardBtn');
    this.wbStatusBadge = document.getElementById('wbStatusBadge');
    this.wbToolButtons = document.querySelectorAll('#wbToolGroup .fx-chip');
    this.wbColorButtons = document.querySelectorAll('#wbColorGroup .wb-color-swatch');
    this.wbWidthRange = document.getElementById('wbWidthRange');
    this.wbUndoBtn = document.getElementById('wbUndoBtn');
    this.wbClearBtn = document.getElementById('wbClearBtn');
    this.wbExportPngBtn = document.getElementById('wbExportPngBtn');
    this.whiteboardCanvas = document.getElementById('whiteboardCanvas');
    this.wbCtx = this.whiteboardCanvas ? this.whiteboardCanvas.getContext('2d') : null;

    this.e2eeToggle = document.getElementById('e2eeToggle');
    this.e2eePassphraseInput = document.getElementById('e2eePassphraseInput');
    this.e2eeApplyBtn = document.getElementById('e2eeApplyBtn');
    this.e2eeStatusBadge = document.getElementById('e2eeStatusBadge');

    this.chatDrawer = document.getElementById('chatDrawer');
    this.closeChatBtn = document.getElementById('closeChatBtn');
    this.chatMessages = document.getElementById('chatMessages');
    this.chatForm = document.getElementById('chatForm');
    this.chatInput = document.getElementById('chatInput');
    this.unreadDot = document.getElementById('unreadDot');

    this.statsHud = document.getElementById('statsHud');
    this.openStatsBtn = document.getElementById('openStatsBtn');
    this.closeStatsHud = document.getElementById('closeStatsHud');
    this.statMosBadge = document.getElementById('statMosBadge');
    this.statRtt = document.getElementById('statRtt');
    this.statJitter = document.getElementById('statJitter');
    this.statBitrate = document.getElementById('statBitrate');
    this.statLoss = document.getElementById('statLoss');
    this.statCodec = document.getElementById('statCodec');
    this.antiLagModeSelect = document.getElementById('antiLagModeSelect');

    this.fxState = { mode: 'none', lowLight: false, bgImage: null, engine: 'Canvas Offline' };
    this.fxRafId = null;
    this.fxVideo = null;
    this.fxCanvas = null;
    this.fxCtx = null;
    this.fxTmpCanvas = null;
    this.fxTmpCtx = null;
    this.fxMaskCanvas = null;
    this.fxMaskCtx = null;
    this.customBgObjectUrl = null;
    this.fxSegmenter = null;
    this.fxSegmenterLoading = false;
    this.fxFps = 30;
    this.audioCtx = null;
    this.audioHighpass = null;
    this.audioCompressor = null;
    this.audioAnalyser = null;
    this.vuIntervalId = null;
    this.audioPreset = 'studio';
    this.antiLagMode = 'auto';
    this.peerRafIds = new Map();
    this.mockRafId = null;
    this.demoTimeouts = [];
    this.polls = [];
    this.spotlightPeerId = null;
    this.pinnedMessage = null;

    this.ccEnabled = false;
    this.ccLanguage = 'id-ID';
    this.ccSize = 'md';
    this.ccRecognition = null;
    this.ccTranscript = [];
    this.ccHideTimer = null;
    this.ccDemoTimer = null;
    this.isHandRaised = false;
    this.isRecording = false;
    this.recordingSessionId = null;

    this.currentRoomId = '';
    this.parentRoomId = '';
    this.peerRole = 'participant';
    this.roomLocked = false;
    this.lobbyEnabled = false;
    this.waitingPeers = new Map();
    this.breakoutRooms = [];
    this.e2eeEnabled = false;
    this.e2eeKey = null;
    this.e2eeKeyId = '';
    this.wbOps = [];
    this.wbTool = 'pen';
    this.wbColor = '#00e5ff';
    this.wbWidth = 3;
    this.wbDrawing = false;
    this.wbPoints = [];
    this.wbStart = null;
    this.wbOpSeq = 0;

    this.openGuideBtn = document.getElementById('openGuideBtn');
    this.guideModalBackdrop = document.getElementById('guideModalBackdrop');
    this.closeGuideBtn = document.getElementById('closeGuideBtn');
    this.closeGuideFooterBtn = document.getElementById('closeGuideFooterBtn');
    this.tabButtons = document.querySelectorAll('.tab-btn');
    this.tabContents = document.querySelectorAll('.tab-content');
  }

  bindEvents() {
    this.joinRoomBtn.addEventListener('click', () => this.handleJoinRoom());
    this.toggleMicBtn.addEventListener('click', () => this.toggleMicrophone());
    this.toggleCamBtn.addEventListener('click', () => this.toggleCamera());
    this.shareScreenBtn.addEventListener('click', () => this.toggleScreenShare());
    this.toggleChatBtn.addEventListener('click', () => this.toggleChatDrawer());
    this.closeChatBtn.addEventListener('click', () => this.toggleChatDrawer(false));
    this.leaveBtn.addEventListener('click', () => this.leaveRoom());

    if (this.toggleFxBtn && this.fxPopover) {
      this.toggleFxBtn.addEventListener('click', () => {
        const opening = this.fxPopover.classList.contains('hidden');
        this.closeAllPopovers();
        if (opening) {
          this.fxPopover.classList.remove('hidden');
          this.toggleFxBtn.classList.add('active-accent');
        }
      });
    }
    this.fxModeButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        this.fxModeButtons.forEach((b) => b.classList.remove('active'));
        btn.classList.add('active');
        this.setVideoFxMode(btn.getAttribute('data-fx') || 'none');
      });
    });
    if (this.lowLightToggle) {
      this.lowLightToggle.addEventListener('change', () => {
        this.fxState.lowLight = this.lowLightToggle.checked;
        if (!this.fxState.lowLight && this.fxState.mode === 'none') {
          this.setVideoFxMode('none');
        } else {
          this.ensureVideoFxPipeline();
        }
      });
    }
    if (this.customBgInput) {
      this.customBgInput.addEventListener('change', (e) => {
        const file = e.target.files?.[0];
        if (!file) return;
        if (this.customBgObjectUrl) {
          URL.revokeObjectURL(this.customBgObjectUrl);
        }
        const objUrl = URL.createObjectURL(file);
        this.customBgObjectUrl = objUrl;
        const img = new Image();
        img.onload = () => {
          this.fxState.bgImage = img;
          this.setVideoFxMode('image');
        };
        img.src = objUrl;
      });
    }

    if (this.toggleAudioStudioBtn && this.audioStudioPopover) {
      this.toggleAudioStudioBtn.addEventListener('click', () => {
        const opening = this.audioStudioPopover.classList.contains('hidden');
        this.closeAllPopovers();
        if (opening) {
          this.audioStudioPopover.classList.remove('hidden');
          this.toggleAudioStudioBtn.classList.add('active-accent');
        }
      });
    }
    if (this.toggleCcBtn && this.captionsPopover) {
      this.toggleCcBtn.addEventListener('click', () => {
        const opening = this.captionsPopover.classList.contains('hidden');
        this.closeAllPopovers();
        if (opening) {
          this.captionsPopover.classList.remove('hidden');
          this.toggleCcBtn.classList.add('active-accent');
        }
      });
    }
    if (this.ccEnabledToggle) {
      this.ccEnabledToggle.addEventListener('change', () => {
        this.setCaptionsEnabled(this.ccEnabledToggle.checked);
      });
    }
    if (this.ccLangSelect) {
      this.ccLangSelect.addEventListener('change', () => {
        this.ccLanguage = this.ccLangSelect.value;
        if (this.ccEnabled) {
          this.stopSpeechRecognition();
          this.startSpeechRecognition();
        }
      });
    }
    this.ccSizeButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        this.ccSizeButtons.forEach((b) => b.classList.remove('active'));
        btn.classList.add('active');
        this.ccSize = btn.getAttribute('data-cc-size') || 'md';
        if (this.captionOverlay) {
          this.captionOverlay.classList.remove('size-sm', 'size-md', 'size-lg');
          this.captionOverlay.classList.add(`size-${this.ccSize}`);
        }
      });
    });
    if (this.exportSrtBtn) {
      this.exportSrtBtn.addEventListener('click', () => this.downloadTranscript('srt'));
    }
    if (this.exportTxtBtn) {
      this.exportTxtBtn.addEventListener('click', () => this.downloadTranscript('txt'));
    }

    if (this.toggleReactionsBtn && this.reactionsPopover) {
      this.toggleReactionsBtn.addEventListener('click', () => {
        const opening = this.reactionsPopover.classList.contains('hidden');
        this.closeAllPopovers();
        if (opening) {
          this.reactionsPopover.classList.remove('hidden');
          this.toggleReactionsBtn.classList.add('active-accent');
        }
      });
    }
    this.reactionPickerButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        const emoji = btn.getAttribute('data-emoji') || '👍';
        this.sendReaction(emoji);
      });
    });
    if (this.raiseHandBtn) {
      this.raiseHandBtn.addEventListener('click', () => this.toggleRaiseHand());
    }
    if (this.toggleRecordBtn) {
      this.toggleRecordBtn.addEventListener('click', () => {
        if (!this.recordPopover) {
          void this.toggleRecording();
          return;
        }
        const opening = this.recordPopover.classList.contains('hidden');
        this.closeAllPopovers();
        if (opening) {
          this.recordPopover.classList.remove('hidden');
          this.toggleRecordBtn.classList.add('active-accent');
        }
      });
    }
    if (this.recFormatSelect || this.recLayoutSelect) {
      const syncRecBadge = () => {
        const fmt = this.recFormatSelect?.value || 'webm';
        const layout = this.recLayoutSelect?.value || 'single';
        if (this.recEngineBadge) {
          this.recEngineBadge.textContent =
            fmt === 'webm' && layout === 'single' ? 'Pure Rust' : 'FFmpeg Isolated';
        }
        if (this.recRtmpUrlRow) {
          this.recRtmpUrlRow.classList.toggle('hidden', fmt !== 'rtmp');
        }
      };
      this.recFormatSelect?.addEventListener('change', syncRecBadge);
      this.recLayoutSelect?.addEventListener('change', syncRecBadge);
    }
    if (this.recordActionBtn) {
      this.recordActionBtn.addEventListener('click', () => void this.toggleRecording());
    }

    if (this.togglePollsBtn && this.pollsPopover) {
      this.togglePollsBtn.addEventListener('click', () => {
        const opening = this.pollsPopover.classList.contains('hidden');
        this.closeAllPopovers();
        if (opening) {
          this.pollsPopover.classList.remove('hidden');
          this.togglePollsBtn.classList.add('active-accent');
        }
      });
    }
    if (this.createPollBtn) {
      this.createPollBtn.addEventListener('click', () => this.createPoll());
    }
    if (this.unpinMsgBtn) {
      this.unpinMsgBtn.addEventListener('click', () => this.unpinMessage());
    }

    if (this.toggleHostBtn && this.hostPopover) {
      this.toggleHostBtn.addEventListener('click', () => {
        const opening = this.hostPopover.classList.contains('hidden');
        this.closeAllPopovers();
        if (opening) {
          this.hostPopover.classList.remove('hidden');
          this.toggleHostBtn.classList.add('active-accent');
        }
      });
    }
    if (this.hostLockToggle) {
      this.hostLockToggle.addEventListener('change', () => {
        this.setRoomLock(this.hostLockToggle.checked);
      });
    }
    if (this.hostLobbyToggle) {
      this.hostLobbyToggle.addEventListener('change', () => {
        this.setLobbyEnabled(this.hostLobbyToggle.checked);
      });
    }
    if (this.createBreakoutBtn) {
      this.createBreakoutBtn.addEventListener('click', () => this.createBreakoutRooms());
    }
    if (this.broadcastBreakoutBtn) {
      this.broadcastBreakoutBtn.addEventListener('click', () => this.broadcastToBreakouts());
    }
    if (this.closeBreakoutsBtn) {
      this.closeBreakoutsBtn.addEventListener('click', () => this.closeBreakoutRooms());
    }

    if (this.e2eeApplyBtn) {
      this.e2eeApplyBtn.addEventListener('click', () => void this.applyE2eePassphrase());
    }
    if (this.e2eeToggle) {
      this.e2eeToggle.addEventListener('change', () => {
        if (this.e2eeToggle.checked) {
          void this.applyE2eePassphrase();
        } else {
          this.disableE2ee();
        }
      });
    }

    if (this.toggleWhiteboardBtn && this.whiteboardModal) {
      this.toggleWhiteboardBtn.addEventListener('click', () => this.toggleWhiteboardModal());
    }
    if (this.closeWhiteboardBtn) {
      this.closeWhiteboardBtn.addEventListener('click', () => this.toggleWhiteboardModal(false));
    }
    this.wbToolButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        this.wbToolButtons.forEach((b) => b.classList.remove('active'));
        btn.classList.add('active');
        this.wbTool = btn.getAttribute('data-wb-tool') || 'pen';
      });
    });
    this.wbColorButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        this.wbColorButtons.forEach((b) => b.classList.remove('active'));
        btn.classList.add('active');
        this.wbColor = btn.getAttribute('data-wb-color') || '#00e5ff';
      });
    });
    if (this.wbWidthRange) {
      this.wbWidthRange.addEventListener('input', () => {
        this.wbWidth = Number(this.wbWidthRange.value) || 3;
      });
    }
    if (this.wbUndoBtn) {
      this.wbUndoBtn.addEventListener('click', () => this.undoWhiteboard());
    }
    if (this.wbClearBtn) {
      this.wbClearBtn.addEventListener('click', () => this.clearWhiteboard());
    }
    if (this.wbExportPngBtn) {
      this.wbExportPngBtn.addEventListener('click', () => this.exportWhiteboardPng());
    }
    this.bindWhiteboardCanvas();
    if (this.audioStudioToggle) {
      this.audioStudioToggle.addEventListener('change', () => this.applyAudioStudioProfile());
    }
    this.audioPresetButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        this.audioPresetButtons.forEach((b) => b.classList.remove('active'));
        btn.classList.add('active');
        this.audioPreset = btn.getAttribute('data-audio-preset') || 'studio';
        this.applyAudioStudioProfile();
      });
    });
    if (this.antiLagModeSelect) {
      this.antiLagModeSelect.addEventListener('change', () => {
        this.antiLagMode = this.antiLagModeSelect.value;
      });
    }

    this.chatForm.addEventListener('submit', (e) => {
      e.preventDefault();
      void this.sendChatMessage();
    });

    this.openStatsBtn.addEventListener('click', () => {
      this.statsHud.classList.toggle('hidden');
    });
    this.closeStatsHud.addEventListener('click', () => {
      this.statsHud.classList.add('hidden');
    });

    this.openGuideBtn.addEventListener('click', () => {
      this.guideModalBackdrop.classList.remove('hidden');
    });
    this.closeGuideBtn.addEventListener('click', () => {
      this.guideModalBackdrop.classList.add('hidden');
    });
    this.closeGuideFooterBtn.addEventListener('click', () => {
      this.guideModalBackdrop.classList.add('hidden');
    });

    this.tabButtons.forEach((btn) => {
      btn.addEventListener('click', () => {
        const targetTab = btn.getAttribute('data-tab');
        this.tabButtons.forEach((b) => b.classList.remove('active'));
        this.tabContents.forEach((c) => c.classList.remove('active'));
        btn.classList.add('active');
        const content = document.getElementById(targetTab);
        if (content) content.classList.add('active');
      });
    });

    this.peerNameInput.addEventListener('input', () => {
      this.updateUserInitials();
    });
  }

  updateUserInitials() {
    const name = this.peerNameInput.value.trim() || 'User';
    this.localTileName.textContent = name;
    const parts = name.split(' ');
    const initials = parts.length > 1
      ? (parts[0][0] + parts[1][0]).toUpperCase()
      : name.substring(0, 2).toUpperCase();
    this.localInitials.textContent = initials;
  }

  async initLocalMedia() {
    this.updateUserInitials();
    try {
      this.localStream = await navigator.mediaDevices.getUserMedia({
        audio: true,
        video: {
          width: { ideal: 1280 },
          height: { ideal: 720 },
          frameRate: { ideal: 30 }
        }
      });
      this.localVideo.srcObject = this.localStream;
      this.localTile.classList.remove('video-off');
      this.setupAudioStudio(this.localStream);
    } catch (err) {
      console.warn('[AlvioApp] WebCam/Mic access not granted or unavailable:', err);
      this.localTile.classList.add('video-off');
      this.generateMockMediaCanvas();
    }
  }

  generateMockMediaCanvas() {
    const canvas = document.createElement('canvas');
    canvas.width = 640;
    canvas.height = 360;
    const ctx = canvas.getContext('2d');
    let hue = 180;

    const draw = () => {
      hue = (hue + 0.5) % 360;
      ctx.fillStyle = `hsl(${hue}, 40%, 12%)`;
      ctx.fillRect(0, 0, canvas.width, canvas.height);

      ctx.fillStyle = '#00e5ff';
      ctx.font = 'bold 24px Outfit, sans-serif';
      ctx.textAlign = 'center';
      ctx.fillText(this.peerNameInput.value || 'Local User', canvas.width / 2, canvas.height / 2 - 10);

      ctx.fillStyle = '#94a3b8';
      ctx.font = '14px Inter, sans-serif';
      ctx.fillText('AlvioRelay WebRTC Local Stream', canvas.width / 2, canvas.height / 2 + 25);

      this.mockRafId = requestAnimationFrame(draw);
    };
    if (this.mockRafId) cancelAnimationFrame(this.mockRafId);
    draw();

    this.localStream = canvas.captureStream(30);
    this.localVideo.srcObject = this.localStream;
    this.localTile.classList.remove('video-off');
  }

  toggleMicrophone() {
    this.isAudioMuted = !this.isAudioMuted;
    if (this.localStream) {
      this.localStream.getAudioTracks().forEach((track) => {
        track.enabled = !this.isAudioMuted;
      });
    }

    const iconOn = this.toggleMicBtn.querySelector('.icon-on');
    const iconOff = this.toggleMicBtn.querySelector('.icon-off');

    if (this.isAudioMuted) {
      this.toggleMicBtn.classList.add('active-off');
      iconOn.classList.add('hidden');
      iconOff.classList.remove('hidden');
      this.localMicIndicator.classList.remove('active');
      this.localMicIndicator.classList.add('muted');
    } else {
      this.toggleMicBtn.classList.remove('active-off');
      iconOn.classList.remove('hidden');
      iconOff.classList.add('hidden');
      this.localMicIndicator.classList.add('active');
      this.localMicIndicator.classList.remove('muted');
    }
  }

  toggleCamera() {
    this.isVideoOff = !this.isVideoOff;
    if (this.localStream) {
      this.localStream.getVideoTracks().forEach((track) => {
        track.enabled = !this.isVideoOff;
      });
    }

    const iconOn = this.toggleCamBtn.querySelector('.icon-on');
    const iconOff = this.toggleCamBtn.querySelector('.icon-off');

    if (this.isVideoOff) {
      this.toggleCamBtn.classList.add('active-off');
      iconOn.classList.add('hidden');
      iconOff.classList.remove('hidden');
      this.localTile.classList.add('video-off');
    } else {
      this.toggleCamBtn.classList.remove('active-off');
      iconOn.classList.remove('hidden');
      iconOff.classList.add('hidden');
      this.localTile.classList.remove('video-off');
    }
  }

  async toggleScreenShare() {
    if (this.isScreenSharing) {
      if (this.screenStream) {
        this.screenStream.getTracks().forEach((t) => t.stop());
      }
      this.localVideo.srcObject = this.localStream;
      this.isScreenSharing = false;
      this.shareScreenBtn.classList.remove('active-accent');
      return;
    }

    try {
      this.screenStream = await navigator.mediaDevices.getDisplayMedia({
        video: { cursor: 'always' },
        audio: false,
      });
      this.localVideo.srcObject = this.screenStream;
      this.isScreenSharing = true;
      this.shareScreenBtn.classList.add('active-accent');

      this.screenStream.getVideoTracks()[0].onended = () => {
        this.toggleScreenShare();
      };
    } catch (err) {
      console.warn('[AlvioApp] Screen share cancelled:', err);
    }
  }

  toggleChatDrawer(forceState) {
    const isHidden = this.chatDrawer.classList.contains('hidden');
    const shouldOpen = forceState !== undefined ? forceState : isHidden;

    if (shouldOpen) {
      this.chatDrawer.classList.remove('hidden');
      this.toggleChatBtn.classList.add('active-accent');
      this.unreadDot.classList.add('hidden');
      this.chatInput.focus();
    } else {
      this.chatDrawer.classList.add('hidden');
      this.toggleChatBtn.classList.remove('active-accent');
    }
  }

  async handleJoinRoom() {
    const url = this.serverUrlInput.value.trim();
    const roomId = this.roomIdInput.value.trim() || 'ruang-utama';
    const peerName = this.peerNameInput.value.trim() || 'Budi Developer';

    this.displayRoomName.textContent = roomId;
    this.setStatus('connecting', 'Menghubungkan...');

    try {
      await this.connectSignaling(url, roomId, peerName);
    } catch (err) {
      console.warn('[AlvioApp] Tidak dapat terhubung ke real backend. Masuk ke Mode Demonstrasi Interaktif:', err);
      this.enterInteractiveDemoMode(roomId, peerName);
    }
  }

  connectSignaling(url, roomId, peerName) {
    return new Promise((resolve, reject) => {
      let resolved = false;

      if (this.ws) {
        const prev = this.ws;
        prev.onopen = null;
        prev.onmessage = null;
        prev.onerror = null;
        prev.onclose = null;
        try {
          prev.close();
        } catch {
        }
        this.ws = null;
      }

      try {
        this.ws = new WebSocket(url);
      } catch (e) {
        return reject(e);
      }

      const connectionTimeout = setTimeout(() => {
        if (!resolved) {
          if (this.ws) this.ws.close();
          reject(new Error('Connection timed out'));
        }
      }, 2500);

      this.ws.onopen = () => {
        clearTimeout(connectionTimeout);
        resolved = true;
        this.isConnected = true;
        this.setStatus('connected', 'Terhubung ke Gateway');

        this.sendSignal('connect', {
          client_version: 'alvio-web-demo-0.4.0',
        });

        this.sendSignal('join', {
          room_id: roomId,
          peer_name: peerName,
        });

        resolve();
      };

      this.ws.onmessage = (event) => {
        try {
          const envelope = JSON.parse(event.data);
          this.handleSignalingMessage(envelope);
        } catch (e) {
          console.error('[Signaling] Parse error:', e);
        }
      };

      this.ws.onerror = (err) => {
        if (!resolved) {
          clearTimeout(connectionTimeout);
          reject(err);
        }
      };

      this.ws.onclose = () => {
        this.setStatus('disconnected', 'Terputus');
        this.isConnected = false;
        this.isInRoom = false;
      };
    });
  }

  handleSignalingMessage(envelope) {
    switch (envelope.type) {
      case 'ack':
        this.selfPeerId = envelope.payload?.peer_id || this.selfPeerId;
        break;
      case 'room_joined': {
        const joinedRoomId = envelope.payload?.room_id || this.currentRoomId;
        const switched = this.currentRoomId && this.currentRoomId !== joinedRoomId;
        this.currentRoomId = joinedRoomId;
        this.isInRoom = true;
        document.getElementById('joinBanner')?.classList.add('hidden');
        if (!this.parentRoomId && joinedRoomId && !joinedRoomId.includes('__bo_')) {
          this.parentRoomId = joinedRoomId;
        }
        if (switched) {
          this.wbOps = [];
          this.redrawWhiteboard();
          this.disableE2ee();
        }
        this.displayRoomName.textContent = joinedRoomId;
        this.setStatus('connected', `Aktif: ${joinedRoomId}`);
        this.selfPeerId = envelope.payload?.self_peer_id || this.selfPeerId;

        this.peerRafIds.forEach((id) => cancelAnimationFrame(id));
        this.peerRafIds.clear();
        this.peers.clear();
        this.videoGrid.querySelectorAll('.video-tile:not(.local-tile)').forEach((t) => t.remove());

        for (const p of envelope.payload?.peers || []) {
          if (p.id === this.selfPeerId && p.role) {
            this.updateLocalRole(p.role);
          } else {
            this.addRemotePeer(p.id, p.name);
          }
        }
        this.updatePeerCounter();
        this.renderBreakoutRooms();
        this.sendSignal('whiteboard_sync_request');
        this.sendSignal('polls_sync_request');
        break;
      }
      case 'peer_joined':
        if (envelope.payload?.peer) {
          if (this.waitingPeers.has(envelope.payload.peer.id)) {
            this.waitingPeers.delete(envelope.payload.peer.id);
            this.renderWaitingPeers();
          }
          this.addRemotePeer(envelope.payload.peer.id, envelope.payload.peer.name);
          this.appendChatMessage('system', `${envelope.payload.peer.name} bergabung ke ruangan`);
        }
        break;
      case 'peer_left':
        this.removeRemotePeer(envelope.payload?.peer_id);
        break;
      case 'room_state_updated':
        this.roomLocked = Boolean(envelope.payload?.locked);
        this.lobbyEnabled = Boolean(envelope.payload?.lobby_enabled);
        if (this.hostLockToggle) this.hostLockToggle.checked = this.roomLocked;
        if (this.hostLobbyToggle) this.hostLobbyToggle.checked = this.lobbyEnabled;
        this.appendChatMessage(
          'system',
          `Status ruangan: ${this.roomLocked ? 'Terkunci' : 'Terbuka'} • Lobby ${this.lobbyEnabled ? 'Aktif' : 'Nonaktif'}.`,
        );
        break;
      case 'waiting_in_lobby':
        this.isInRoom = false;
        this.setStatus('connecting', `Lobby: ${envelope.payload?.room_id || ''}`);
        this.appendChatMessage('system', envelope.payload?.message || 'Menunggu persetujuan host di ruang tunggu...');
        break;
      case 'lobby_peer_waiting':
        if (envelope.payload?.peer?.id) {
          this.waitingPeers.set(envelope.payload.peer.id, envelope.payload.peer);
          this.renderWaitingPeers();
          this.appendChatMessage('system', `${envelope.payload.peer.name} menunggu di lobby.`);
        }
        break;
      case 'lobby_rejected':
        this.appendChatMessage('system', `Permintaan masuk ditolak: ${envelope.payload?.reason || 'Ditolak host'}`);
        this.leaveRoom();
        break;
      case 'peer_kicked':
        this.appendChatMessage('system', `Anda dikeluarkan dari ruangan: ${envelope.payload?.reason || 'Oleh moderator'}`);
        this.leaveRoom();
        break;
      case 'mute_requested':
        if (envelope.payload?.kind === 'audio' && !this.isAudioMuted) {
          this.toggleMicrophone();
        } else if (envelope.payload?.kind === 'video' && !this.isVideoOff) {
          this.toggleCamera();
        }
        this.appendChatMessage('system', `Host meminta Anda mematikan ${envelope.payload?.kind || 'media'}.`);
        break;
      case 'peer_role_updated':
        if (envelope.payload?.peer_id === this.selfPeerId) {
          this.updateLocalRole(envelope.payload.role);
          this.appendChatMessage('system', `Peran Anda diperbarui menjadi: ${envelope.payload.role}`);
        }
        break;
      case 'breakout_rooms_updated':
        this.parentRoomId = envelope.payload?.parent_room_id || this.parentRoomId;
        this.breakoutRooms = Array.isArray(envelope.payload?.rooms) ? envelope.payload.rooms : [];
        this.renderBreakoutRooms();
        break;
      case 'move_to_room': {
        const target = envelope.payload?.target_room_id;
        if (target) {
          this.appendChatMessage(
            'system',
            `Berpindah ke ruangan "${envelope.payload?.room_name || target}" (${envelope.payload?.reason || 'breakout'}).`,
          );
          this.switchToRoom(target);
        }
        break;
      }
      case 'breakout_announcement':
        this.appendChatMessage(
          'system',
          `📢 [${envelope.payload?.from_peer_name || 'Host'}] ${envelope.payload?.message || ''}`,
        );
        break;
      case 'encrypted_message_received':
        void this.handleEncryptedMessageReceived(envelope.payload);
        break;
      case 'whiteboard_event':
        if (envelope.payload?.op) {
          this.applyWhiteboardOp(envelope.payload.op);
        }
        break;
      case 'whiteboard_snapshot':
        if (Array.isArray(envelope.payload?.ops)) {
          this.wbOps = envelope.payload.ops.slice(-500);
          this.redrawWhiteboard();
          if (this.wbStatusBadge) {
            this.wbStatusBadge.textContent = `Tersinkron (${this.wbOps.length} op)`;
          }
        }
        break;
      case 'poll_created':
        if (envelope.payload?.poll) {
          this.upsertPoll(envelope.payload.poll);
          this.appendChatMessage('system', `Poll baru: ${envelope.payload.poll.question}`);
        }
        break;
      case 'poll_updated':
        if (envelope.payload?.poll) {
          this.upsertPoll(envelope.payload.poll);
        }
        break;
      case 'poll_closed':
        if (envelope.payload?.poll_id) {
          const target = this.polls.find((p) => p.id === envelope.payload.poll_id);
          if (target) target.closed = true;
          this.renderPolls();
        }
        break;
      case 'polls_snapshot':
        if (Array.isArray(envelope.payload?.polls)) {
          this.polls = envelope.payload.polls;
          this.renderPolls();
        }
        break;
      case 'spotlight_updated':
        this.applySpotlight(envelope.payload?.peer_id || null);
        break;
      case 'pinned_message_updated':
        this.applyPinnedMessage(envelope.payload?.message || null);
        break;
      case 'lobby_message_received':
        this.appendChatMessage(
          'system',
          `[Lobby dari ${envelope.payload?.from_peer_name || 'Host'}] ${envelope.payload?.text || ''}`,
        );
        break;
      case 'error':
        this.appendChatMessage(
          'system',
          `Error [${envelope.payload?.code || 'ERR'}]: ${envelope.payload?.message || 'Terjadi kesalahan.'}`,
        );
        break;
      case 'data_received': {
        const raw = envelope.payload?.payload;
        if (typeof raw === 'string' && raw.startsWith('{')) {
          try {
            const evt = JSON.parse(raw);
            if (evt?.__alvio_event === 'reaction' && evt.emoji) {
              this.spawnFloatingReaction(evt.emoji);
              break;
            }
            if (evt?.__alvio_event === 'hand') {
              this.setTileHandRaised(envelope.payload?.source_peer_id, Boolean(evt.raised));
              break;
            }
          } catch {
          }
        }
        this.appendChatMessage('remote', raw, envelope.payload?.source_peer_id);
        break;
      }
      case 'active_speakers_changed': {
        const speakingIds = new Set(
          (envelope.payload?.speakers || [])
            .filter((s) => s.speaking)
            .map((s) => s.peer_id),
        );
        this.localTile?.classList.toggle('active-speaker', speakingIds.has(this.selfPeerId));
        this.peers.forEach((_, pid) => {
          const tile = document.getElementById(`tile-${pid}`);
          if (tile) tile.classList.toggle('active-speaker', speakingIds.has(pid));
        });
        break;
      }
      case 'caption_received': {
        const p = envelope.payload;
        if (p?.text) {
          this.displayCaption({
            peerId: p.peer_id || 'remote',
            peerName: p.peer_name || 'Peserta',
            text: p.text,
            language: p.language || 'id-ID',
            isFinal: Boolean(p.is_final),
            timestampMs: p.timestamp_ms || Date.now(),
          });
        }
        break;
      }
    }
  }

  sendSignal(type, payload) {
    if (this.ws && this.ws.readyState === WebSocket.OPEN) {
      const envelope = {
        version: 1,
        id: `msg_${Math.random().toString(36).substring(2, 9)}`,
        type,
      };
      if (payload !== undefined) {
        envelope.payload = payload;
      }
      this.ws.send(JSON.stringify(envelope));
    }
  }

  enterInteractiveDemoMode(roomId, peerName) {
    this.isDemoMode = true;
    this.isInRoom = true;
    this.currentRoomId = roomId;
    this.parentRoomId = roomId;
    this.updateLocalRole('host');
    this.setStatus('connected', `Demo Mode: ${roomId}`);
    document.getElementById('joinBanner').classList.add('hidden');
    this.redrawWhiteboard();

    this.appendChatMessage('system', `Anda memasuki demo interaktif AlvioRelay SFU di ruangan "${roomId}".`);

    this.demoTimeouts.push(setTimeout(() => {
      if (!this.isDemoMode) return;
      this.addRemotePeer('peer-sarah-101', 'Sarah Tan (Singapore)', 'high');
      this.appendChatMessage('remote', 'Halo semuanya! Audio & video lancar via Alvio SFU.', 'Sarah Tan');
    }, 600));

    this.demoTimeouts.push(setTimeout(() => {
      if (!this.isDemoMode) return;
      this.addRemotePeer('peer-kenji-202', 'Kenji Sato (Tokyo)', 'medium');
    }, 1400));

    this.demoTimeouts.push(setTimeout(() => {
      if (!this.isDemoMode) return;
      this.addRemotePeer('peer-alvio-bot', 'Alvio AI Assistant', 'high');
      this.appendChatMessage('remote', 'Latency RTT saat ini: 12ms. Zero frame drop terdeteksi.', 'Alvio AI Assistant');
    }, 2200));
  }

  addRemotePeer(peerId, name, initialLayer = 'high') {
    if (this.peers.has(peerId)) return;

    const safeId = String(peerId).replace(/[^a-zA-Z0-9_-]/g, '');
    const safeName = String(name || 'Peserta');
    this.peers.set(peerId, { id: peerId, name: safeName, layer: initialLayer });

    const tile = document.createElement('div');
    tile.className = 'video-tile';
    tile.id = `tile-${safeId}`;

    const initials = safeName.split(' ').filter(Boolean).map((n) => n[0]).join('').substring(0, 2).toUpperCase() || 'P';
    const resText = initialLayer === 'high' ? '720p' : initialLayer === 'medium' ? '360p' : '180p';

    const wrapper = document.createElement('div');
    wrapper.className = 'video-wrapper';
    const canvas = document.createElement('canvas');
    canvas.id = `canvas-${safeId}`;
    canvas.width = 640;
    canvas.height = 360;
    const watermark = document.createElement('div');
    watermark.className = 'tile-watermark';
    watermark.textContent = 'Alvio Simulcast Stream';
    wrapper.appendChild(canvas);
    wrapper.appendChild(watermark);

    const controls = document.createElement('div');
    controls.className = 'simulcast-controls';
    for (const [layer, label, title] of [
      ['high', 'High', '720p HD'],
      ['medium', 'Med', '360p SD'],
      ['low', 'Low', '180p Low Bandwidth'],
    ]) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `simulcast-btn ${initialLayer === layer ? 'active' : ''}`;
      btn.setAttribute('data-layer', layer);
      btn.title = title;
      btn.textContent = label;
      controls.appendChild(btn);
    }
    const spotBtn = document.createElement('button');
    spotBtn.type = 'button';
    spotBtn.className = 'spotlight-btn';
    spotBtn.title = 'Spotlight Peserta';
    spotBtn.textContent = 'Pin';
    spotBtn.addEventListener('click', () => this.toggleSpotlight(peerId));
    controls.appendChild(spotBtn);

    const overlay = document.createElement('div');
    overlay.className = 'tile-overlay';
    const info = document.createElement('div');
    info.className = 'tile-info';
    const nameEl = document.createElement('span');
    nameEl.className = 'peer-name';
    nameEl.textContent = safeName;
    info.appendChild(nameEl);

    const indicators = document.createElement('div');
    indicators.className = 'tile-indicators';
    const mic = document.createElement('div');
    mic.className = 'mic-status active';
    mic.title = 'Mikrofon Aktif';
    mic.innerHTML = '<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3Z"/><path d="M19 10v2a7 7 0 0 1-14 0v-2"/><line x1="12" y1="19" x2="12" y2="22"/></svg>';
    const badge = document.createElement('div');
    badge.className = 'layer-badge';
    badge.id = `badge-${safeId}`;
    badge.textContent = `${initialLayer.toUpperCase()} ${resText}`;
    indicators.appendChild(mic);
    indicators.appendChild(badge);
    overlay.appendChild(info);
    overlay.appendChild(indicators);

    tile.appendChild(wrapper);
    tile.appendChild(controls);
    tile.appendChild(overlay);

    this.videoGrid.appendChild(tile);
    this.startPeerCanvasAnimation(peerId, `canvas-${safeId}`, safeName, initials);

    const btns = tile.querySelectorAll('.simulcast-btn');
    btns.forEach((btn) => {
      btn.addEventListener('click', () => {
        const layer = btn.getAttribute('data-layer');
        btns.forEach((b) => b.classList.remove('active'));
        btn.classList.add('active');
        this.switchPeerLayer(peerId, layer);
      });
    });

    this.updatePeerCounter();
  }

  switchPeerLayer(peerId, layer) {
    const peer = this.peers.get(peerId);
    if (!peer) return;

    peer.layer = layer;
    const badge = document.getElementById(`badge-${peerId}`);
    if (badge) {
      const resText = layer === 'high' ? '720p' : layer === 'medium' ? '360p' : '180p';
      badge.textContent = `${layer.toUpperCase()} ${resText}`;
    }

    if (!this.isDemoMode) {
      this.sendSignal('layer_select', {
        track_id: `trk_${peerId}`,
        layer: layer,
      });
    } else {
      console.log(`[Simulcast] Dynamic layer switched for ${peer.name} to ${layer}`);
    }
  }

  removeRemotePeer(peerId) {
    const rafId = this.peerRafIds.get(peerId);
    if (rafId) {
      cancelAnimationFrame(rafId);
      this.peerRafIds.delete(peerId);
    }
    const safeId = String(peerId).replace(/[^a-zA-Z0-9_-]/g, '');
    const tile = document.getElementById(`tile-${safeId}`);
    if (tile) tile.remove();
    this.peers.delete(peerId);
    if (this.spotlightPeerId === peerId) this.applySpotlight(null);
    this.updatePeerCounter();
  }

  updatePeerCounter() {
    const total = this.peers.size + 1;
    this.peerCountText.textContent = `${total} Peserta`;
  }

  startPeerCanvasAnimation(peerId, canvasId, name, initials) {
    const canvas = document.getElementById(canvasId);
    if (!canvas) return;
    const ctx = canvas.getContext('2d');
    let phase = Math.random() * 100;

    const render = () => {
      if (!this.peers.has(peerId)) return;
      phase += 0.02;
      ctx.fillStyle = '#0c1220';
      ctx.fillRect(0, 0, canvas.width, canvas.height);

      ctx.strokeStyle = 'rgba(0, 229, 255, 0.15)';
      ctx.lineWidth = 2;
      ctx.beginPath();
      for (let x = 0; x < canvas.width; x += 10) {
        const y = canvas.height / 2 + Math.sin(x * 0.015 + phase) * 25;
        if (x === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();

      ctx.fillStyle = 'rgba(22, 31, 51, 0.8)';
      ctx.beginPath();
      ctx.arc(canvas.width / 2, canvas.height / 2 - 15, 45, 0, Math.PI * 2);
      ctx.fill();
      ctx.strokeStyle = 'rgba(0, 229, 255, 0.4)';
      ctx.stroke();

      ctx.fillStyle = '#f1f5f9';
      ctx.font = 'bold 24px Outfit, sans-serif';
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.fillText(initials, canvas.width / 2, canvas.height / 2 - 15);

      ctx.fillStyle = '#cbd5e1';
      ctx.font = '14px Inter, sans-serif';
      ctx.fillText(name, canvas.width / 2, canvas.height / 2 + 50);

      const id = requestAnimationFrame(render);
      this.peerRafIds.set(peerId, id);
    };
    render();
  }

  async sendChatMessage() {
    const text = this.chatInput.value.trim();
    if (!text) return;

    this.chatInput.value = '';

    if (text.startsWith('/pin ')) {
      const pinned = text.slice(5).trim();
      if (pinned) this.pinMessage(pinned);
      return;
    }

    if (this.e2eeEnabled && this.e2eeKey) {
      this.appendChatMessage('you', text, undefined, true);
      try {
        const encrypted = await this.encryptE2eeText(text);
        if (!this.isDemoMode) {
          this.sendSignal('encrypted_message', {
            destination_peer_ids: [],
            key_id: encrypted.keyId,
            iv_b64: encrypted.ivB64,
            ciphertext_b64: encrypted.ciphertextB64,
            sender_pub_key_b64: null,
          });
        } else {
          const roundtrip = await this.decryptE2eeText(encrypted.ivB64, encrypted.ciphertextB64);
          setTimeout(() => {
            this.appendChatMessage('remote', `[Echo terdekripsi] ${roundtrip}`, 'Sarah Tan', true);
          }, 700);
        }
      } catch (err) {
        this.appendChatMessage('system', `Gagal mengenkripsi pesan E2EE: ${err.message || err}`);
      }
      return;
    }

    this.appendChatMessage('you', text);

    if (!this.isDemoMode) {
      this.sendSignal('data_message', {
        destination_peer_ids: [],
        payload: text,
        reliable: true,
      });
    } else {
      setTimeout(() => {
        const replies = [
          'Pesan diterima melalui SCTP Data Channel!',
          'Streaming lancar, latency stabil sub-15ms.',
          'Mantap, layer simulcast adaptif berjalan mulus!',
        ];
        const randomReply = replies[Math.floor(Math.random() * replies.length)];
        this.appendChatMessage('remote', randomReply, 'Sarah Tan');
      }, 1000);
    }
  }

  appendChatMessage(type, text, senderName, isEncrypted = false) {
    const msgDiv = document.createElement('div');
    msgDiv.className = `chat-msg ${type}`;
    const lockBadge = isEncrypted ? '<span class="msg-e2ee-lock">🔒 E2EE</span>' : '';

    if (type === 'system') {
      msgDiv.innerHTML = `<span class="system-text">${this.escapeHTML(String(text || ''))}</span>`;
    } else if (type === 'you') {
      msgDiv.innerHTML = `
        <span class="msg-sender">Anda${lockBadge}</span>
        <div class="msg-bubble">${this.escapeHTML(String(text || ''))}</div>
      `;
    } else {
      msgDiv.innerHTML = `
        <span class="msg-sender">${this.escapeHTML(String(senderName || 'Peserta'))}${lockBadge}</span>
        <div class="msg-bubble">${this.escapeHTML(String(text || ''))}</div>
      `;
      if (this.chatDrawer.classList.contains('hidden')) {
        this.unreadDot.classList.remove('hidden');
      }
    }

    this.chatMessages.appendChild(msgDiv);
    this.chatMessages.scrollTop = this.chatMessages.scrollHeight;
  }

  escapeHTML(str) {
    return String(str)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');
  }

  setStatus(state, label) {
    this.statusDot.className = `pulse-indicator ${state}`;
    this.statusLabel.textContent = label;
  }

  setupAudioStudio(stream) {
    if (!stream || !stream.getAudioTracks().length) return;
    try {
      const AudioCtx = window.AudioContext || window.webkitAudioContext;
      if (!AudioCtx) return;
      if (this.audioCtx) this.audioCtx.close().catch(() => {});
      this.audioCtx = new AudioCtx({ sampleRate: 48000 });
      const src = this.audioCtx.createMediaStreamSource(stream);
      this.audioHighpass = this.audioCtx.createBiquadFilter();
      this.audioHighpass.type = 'highpass';
      this.audioCompressor = this.audioCtx.createDynamicsCompressor();
      this.audioAnalyser = this.audioCtx.createAnalyser();
      this.audioAnalyser.fftSize = 512;

      src.connect(this.audioHighpass);
      this.audioHighpass.connect(this.audioCompressor);
      this.audioCompressor.connect(this.audioAnalyser);
      this.applyAudioStudioProfile();

      if (this.audioEngineBadge) {
        this.audioEngineBadge.textContent = 'WebAudio 48kHz DSP';
      }

      if (this.vuIntervalId) {
        clearInterval(this.vuIntervalId);
        this.vuIntervalId = null;
      }
      const buf = new Float32Array(this.audioAnalyser.fftSize);
      this.vuIntervalId = setInterval(() => {
        if (!this.audioAnalyser || !this.audioVuFill || !this.audioVadBadge) return;
        this.audioAnalyser.getFloatTimeDomainData(buf);
        let sumSq = 0;
        for (let i = 0; i < buf.length; i++) sumSq += buf[i] * buf[i];
        const rms = Math.sqrt(sumSq / buf.length);
        const db = rms <= 1e-5 ? -90 : 20 * Math.log10(rms);
        const pct = Math.min(100, Math.max(0, Math.round(((db + 60) / 54) * 100)));
        this.audioVuFill.style.width = `${pct}%`;
        const speaking = !this.isAudioMuted && db > -40;
        this.audioVadBadge.textContent = speaking ? 'SPEAKING' : 'IDLE';
        this.audioVadBadge.classList.toggle('speaking', speaking);
        this.localTile.classList.toggle('active-speaker', speaking);
      }, 90);
    } catch (err) {
      console.warn('[AudioStudio] Init skipped:', err);
    }
  }

  applyAudioStudioProfile() {
    if (!this.audioCtx || !this.audioHighpass || !this.audioCompressor) return;
    const enabled = this.audioStudioToggle ? this.audioStudioToggle.checked : true;
    const active = enabled && this.audioPreset !== 'raw';
    const now = this.audioCtx.currentTime;
    if (!active) {
      this.audioHighpass.frequency.setTargetAtTime(10, now, 0.02);
      this.audioCompressor.threshold.setTargetAtTime(0, now, 0.02);
      this.audioCompressor.ratio.setTargetAtTime(1, now, 0.02);
    } else if (this.audioPreset === 'broadcast') {
      this.audioHighpass.frequency.setTargetAtTime(95, now, 0.02);
      this.audioCompressor.threshold.setTargetAtTime(-24, now, 0.02);
      this.audioCompressor.ratio.setTargetAtTime(4.5, now, 0.02);
    } else {
      this.audioHighpass.frequency.setTargetAtTime(85, now, 0.02);
      this.audioCompressor.threshold.setTargetAtTime(-18, now, 0.02);
      this.audioCompressor.ratio.setTargetAtTime(3.0, now, 0.02);
    }
  }

  setVideoFxMode(mode) {
    this.fxState.mode = mode;
    if (mode === 'none' && !this.fxState.lowLight) {
      if (this.fxRafId) {
        cancelAnimationFrame(this.fxRafId);
        this.fxRafId = null;
      }
      if (this.localStream) {
        this.localVideo.srcObject = this.localStream;
      }
      if (this.fxEngineBadge) {
        this.fxEngineBadge.textContent = 'Bypass • 30 FPS';
      }
      return;
    }
    this.ensureVideoFxPipeline();
    void this.tryLoadMediaPipe();
  }

  async tryLoadMediaPipe() {
    if (this.fxSegmenter || this.fxSegmenterLoading) return;
    this.fxSegmenterLoading = true;
    try {
      const vision = await import('https://cdn.jsdelivr.net/npm/@mediapipe/tasks-vision@0.10.14/vision_bundle.mjs');
      const fileset = await vision.FilesetResolver.forVisionTasks(
        'https://cdn.jsdelivr.net/npm/@mediapipe/tasks-vision@0.10.14/wasm',
      );
      this.fxSegmenter = await vision.ImageSegmenter.createFromOptions(fileset, {
        baseOptions: {
          modelAssetPath:
            'https://storage.googleapis.com/mediapipe-models/image_segmenter/selfie_segmenter/float16/latest/selfie_segmenter.tflite',
          delegate: 'GPU',
        },
        runningMode: 'VIDEO',
        outputCategoryMask: false,
        outputConfidenceMasks: true,
      });
      this.fxState.engine = 'MediaPipe GPU';
    } catch {
      this.fxState.engine = 'Canvas Offline';
    } finally {
      this.fxSegmenterLoading = false;
    }
  }

  ensureVideoFxPipeline() {
    if (!this.localStream) return;
    if (!this.fxVideo) {
      this.fxVideo = document.createElement('video');
      this.fxVideo.muted = true;
      this.fxVideo.playsInline = true;
    }
    if (this.fxVideo.srcObject !== this.localStream) {
      this.fxVideo.srcObject = this.localStream;
      this.fxVideo.play().catch(() => {});
    }
    if (!this.fxCanvas) {
      this.fxCanvas = document.createElement('canvas');
      this.fxCanvas.width = 640;
      this.fxCanvas.height = 360;
      this.fxCtx = this.fxCanvas.getContext('2d');
    }
    this.localVideo.srcObject = this.fxCanvas.captureStream(30);
    if (!this.fxRafId) {
      let lastTs = performance.now();
      let frames = 0;
      const render = (ts) => {
        this.renderVideoFxFrame(ts);
        frames++;
        if (ts - lastTs >= 1000) {
          this.fxFps = frames;
          frames = 0;
          lastTs = ts;
          if (this.fxEngineBadge) {
            this.fxEngineBadge.textContent = `${this.fxState.engine} • ${this.fxFps} FPS`;
          }
        }
        this.fxRafId = requestAnimationFrame(render);
      };
      this.fxRafId = requestAnimationFrame(render);
    }
  }

  renderVideoFxFrame(ts) {
    if (!this.fxVideo || !this.fxCanvas || !this.fxCtx || this.fxVideo.readyState < 2) return;
    const ctx = this.fxCtx;
    const w = this.fxCanvas.width;
    const h = this.fxCanvas.height;
    const filter = this.fxState.lowLight ? 'brightness(1.2) contrast(1.08) saturate(1.1)' : 'none';
    const mode = this.fxState.mode;

    if (mode === 'none') {
      ctx.save();
      ctx.filter = filter;
      ctx.drawImage(this.fxVideo, 0, 0, w, h);
      ctx.restore();
      return;
    }

    if (mode === 'blur-soft' || mode === 'blur-strong') {
      ctx.save();
      ctx.filter = `blur(${mode === 'blur-strong' ? 18 : 8}px) brightness(0.9)`;
      ctx.drawImage(this.fxVideo, -12, -12, w + 24, h + 24);
      ctx.restore();
    } else if (mode === 'image' && this.fxState.bgImage) {
      ctx.drawImage(this.fxState.bgImage, 0, 0, w, h);
    } else {
      const grad = ctx.createLinearGradient(0, 0, w, h);
      if (mode === 'cyberpunk') {
        grad.addColorStop(0, '#0f0728');
        grad.addColorStop(1, '#052b3f');
      } else {
        grad.addColorStop(0, '#0d172a');
        grad.addColorStop(1, '#1a2740');
      }
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, w, h);
    }

    if (!this.fxTmpCanvas) {
      this.fxTmpCanvas = document.createElement('canvas');
      this.fxTmpCtx = this.fxTmpCanvas.getContext('2d');
    }
    if (this.fxTmpCanvas.width !== w || this.fxTmpCanvas.height !== h) {
      this.fxTmpCanvas.width = w;
      this.fxTmpCanvas.height = h;
    }
    const tctx = this.fxTmpCtx;
    tctx.save();
    tctx.clearRect(0, 0, w, h);
    tctx.filter = filter;
    tctx.drawImage(this.fxVideo, 0, 0, w, h);
    tctx.globalCompositeOperation = 'destination-in';

    let usedMp = false;
    if (this.fxSegmenter) {
      let res = null;
      let mask = null;
      try {
        res = this.fxSegmenter.segmentForVideo(this.fxVideo, ts);
        mask = res?.confidenceMasks?.[0];
        if (mask) {
          const data = mask.getAsFloat32Array();
          if (!this.fxMaskCanvas) {
            this.fxMaskCanvas = document.createElement('canvas');
            this.fxMaskCtx = this.fxMaskCanvas.getContext('2d');
          }
          if (this.fxMaskCanvas.width !== mask.width || this.fxMaskCanvas.height !== mask.height) {
            this.fxMaskCanvas.width = mask.width;
            this.fxMaskCanvas.height = mask.height;
          }
          const imgData = this.fxMaskCtx.createImageData(mask.width, mask.height);
          for (let i = 0; i < data.length; i++) {
            imgData.data[i * 4 + 3] = Math.round(Math.min(1, Math.max(0, data[i])) * 255);
          }
          this.fxMaskCtx.putImageData(imgData, 0, 0);
          tctx.drawImage(this.fxMaskCanvas, 0, 0, w, h);
          usedMp = true;
        }
      } catch {
        usedMp = false;
      } finally {
        if (mask && typeof mask.close === 'function') mask.close();
        if (res && typeof res.close === 'function') res.close();
      }
    }
    if (!usedMp) {
      const g = tctx.createRadialGradient(w * 0.5, h * 0.48, w * 0.16, w * 0.5, h * 0.52, w * 0.45);
      g.addColorStop(0, 'rgba(255,255,255,1)');
      g.addColorStop(1, 'rgba(255,255,255,0)');
      tctx.fillStyle = g;
      tctx.fillRect(0, 0, w, h);
    }
    tctx.restore();
    ctx.drawImage(this.fxTmpCanvas, 0, 0, w, h);

    if (mode === 'ar') {
      ctx.strokeStyle = 'rgba(0, 229, 255, 0.65)';
      ctx.lineWidth = 3;
      ctx.strokeRect(10, 10, w - 20, h - 20);
      ctx.fillStyle = 'rgba(8, 13, 25, 0.8)';
      ctx.fillRect(18, h - 56, 260, 40);
      ctx.fillStyle = '#00e5ff';
      ctx.fillRect(18, h - 56, 4, 40);
      ctx.fillStyle = '#f8fafc';
      ctx.font = 'bold 14px Inter, sans-serif';
      ctx.fillText(this.peerNameInput.value.trim() || 'Alvio Developer', 30, h - 38);
      ctx.fillStyle = '#94a3b8';
      ctx.font = '10px Inter, sans-serif';
      ctx.fillText('ALVIO AR STUDIO • LIVE', 30, h - 24);
    }
  }

  startStatsTimer() {
    setInterval(() => {
      if (this.isInRoom) {
        const jitterVal = Math.max(0.4, 1.8 + (Math.random() * 2.4 - 1.2));
        const rtt = Math.max(9, Math.round(13 + (this.antiLagMode === 'low-latency' ? -2 : 1) + (Math.random() * 4 - 2)));
        const baseBitrate = this.antiLagMode === 'low-latency' ? 1.4 : this.antiLagMode === 'hd' ? 2.6 : 2.1;
        const bitrate = (baseBitrate + Math.random() * 0.3).toFixed(1);
        const mos = Math.min(4.5, Math.max(1.0, 4.45 - rtt * 0.008 - jitterVal * 0.03));

        this.statRtt.textContent = `${rtt} ms`;
        if (this.statJitter) this.statJitter.textContent = `${jitterVal.toFixed(1)} ms`;
        this.statBitrate.textContent = `${bitrate} Mbps`;
        this.statLoss.textContent = '0.0 %';
        if (this.statCodec) {
          this.statCodec.textContent = 'VP8 / Opus FEC+DTX';
        }
        if (this.statMosBadge) {
          const grade = mos >= 4.0 ? 'excellent' : mos >= 3.5 ? 'good' : mos >= 2.8 ? 'fair' : 'poor';
          this.statMosBadge.className = `hud-val mos-badge ${grade}`;
          this.statMosBadge.textContent = `${grade.toUpperCase()} ${mos.toFixed(2)}`;
        }
      }
    }, 2000);
  }

  leaveRoom() {
    this.stopSpeechRecognition();
    this.stopDemoCaptions();
    if (this.ccHideTimer) {
      clearTimeout(this.ccHideTimer);
      this.ccHideTimer = null;
    }
    for (const id of this.demoTimeouts) clearTimeout(id);
    this.demoTimeouts = [];
    this.peerRafIds.forEach((id) => cancelAnimationFrame(id));
    this.peerRafIds.clear();
    if (this.customBgObjectUrl) {
      URL.revokeObjectURL(this.customBgObjectUrl);
      this.customBgObjectUrl = null;
    }
    if (this.ws) {
      this.ws.close();
      this.ws = null;
    }
    this.peers.clear();
    const remoteTiles = this.videoGrid.querySelectorAll('.video-tile:not(.local-tile)');
    remoteTiles.forEach((t) => t.remove());

    this.isInRoom = false;
    this.isDemoMode = false;
    this.isHandRaised = false;
    this.isRecording = false;
    this.recordingSessionId = null;
    this.currentRoomId = '';
    this.parentRoomId = '';
    this.roomLocked = false;
    this.lobbyEnabled = false;
    this.waitingPeers.clear();
    this.breakoutRooms = [];
    this.polls = [];
    this.renderPolls();
    this.applySpotlight(null);
    this.applyPinnedMessage(null);
    this.wbOps = [];
    this.updateLocalRole('participant');
    if (this.hostLockToggle) this.hostLockToggle.checked = false;
    if (this.hostLobbyToggle) this.hostLobbyToggle.checked = false;
    this.renderWaitingPeers();
    this.renderBreakoutRooms();
    this.redrawWhiteboard();
    this.disableE2ee();
    this.toggleWhiteboardModal(false);
    this.closeAllPopovers();
    this.toggleRecordBtn?.classList.remove('recording');
    this.raiseHandBtn?.classList.remove('active');
    this.setTileHandRaised(this.selfPeerId, false);
    this.setStatus('disconnected', 'Standby');
    this.updatePeerCounter();
    document.getElementById('joinBanner').classList.remove('hidden');
    this.appendChatMessage('system', 'Anda telah meninggalkan ruangan.');
  }

  closeAllPopovers() {
    this.fxPopover?.classList.add('hidden');
    this.audioStudioPopover?.classList.add('hidden');
    this.captionsPopover?.classList.add('hidden');
    this.reactionsPopover?.classList.add('hidden');
    this.recordPopover?.classList.add('hidden');
    this.pollsPopover?.classList.add('hidden');
    this.hostPopover?.classList.add('hidden');
    this.toggleFxBtn?.classList.remove('active-accent');
    this.toggleAudioStudioBtn?.classList.remove('active-accent');
    this.toggleCcBtn?.classList.remove('active-accent');
    this.toggleReactionsBtn?.classList.remove('active-accent');
    this.toggleRecordBtn?.classList.remove('active-accent');
    this.togglePollsBtn?.classList.remove('active-accent');
    this.toggleHostBtn?.classList.remove('active-accent');
  }

  setCaptionsEnabled(enabled) {
    this.ccEnabled = Boolean(enabled);
    if (this.ccEnabledToggle) this.ccEnabledToggle.checked = this.ccEnabled;
    if (!this.ccEnabled) {
      this.stopSpeechRecognition();
      this.stopDemoCaptions();
      if (this.ccHideTimer) {
        clearTimeout(this.ccHideTimer);
        this.ccHideTimer = null;
      }
      this.captionOverlay?.classList.add('hidden');
      return;
    }
    const started = this.startSpeechRecognition();
    if (!started && this.ccEngineBadge) {
      this.ccEngineBadge.textContent = 'Demo / Manual CC';
    }
    if (this.isDemoMode || !started) {
      this.startDemoCaptions();
    }
  }

  startSpeechRecognition() {
    const SpeechRec = window.SpeechRecognition || window.webkitSpeechRecognition;
    if (!SpeechRec) return false;
    this.stopSpeechRecognition();
    const rec = new SpeechRec();
    rec.continuous = true;
    rec.interimResults = true;
    rec.lang = this.ccLanguage;
    rec.onresult = (event) => {
      for (let i = event.resultIndex; i < event.results.length; i++) {
        const res = event.results[i];
        const text = String(res?.[0]?.transcript || '').trim();
        if (!text) continue;
        const entry = {
          peerId: this.selfPeerId,
          peerName: this.peerNameInput.value.trim() || 'Anda',
          text,
          language: this.ccLanguage,
          isFinal: Boolean(res.isFinal),
          timestampMs: Date.now(),
        };
        this.displayCaption(entry);
        if (!this.isDemoMode && this.isInRoom) {
          this.sendSignal('caption', {
            text: entry.text.slice(0, 500),
            language: entry.language,
            is_final: entry.isFinal,
          });
        }
      }
    };
    rec.onerror = (event) => {
      const code = String(event?.error || '');
      if (code === 'not-allowed' || code === 'service-not-allowed' || code === 'audio-capture') {
        this.ccEnabled = false;
        if (this.ccEnabledToggle) this.ccEnabledToggle.checked = false;
        this.stopSpeechRecognition();
      }
    };
    rec.onend = () => {
      if (this.ccEnabled && this.ccRecognition === rec) {
        try {
          rec.start();
        } catch {
        }
      }
    };
    this.ccRecognition = rec;
    if (this.ccEngineBadge) this.ccEngineBadge.textContent = 'Web Speech API';
    try {
      rec.start();
      return true;
    } catch {
      this.ccRecognition = null;
      return false;
    }
  }

  stopSpeechRecognition() {
    const rec = this.ccRecognition;
    this.ccRecognition = null;
    if (rec) {
      try {
        rec.onend = null;
        rec.stop();
      } catch {
      }
    }
  }

  startDemoCaptions() {
    this.stopDemoCaptions();
    const samples = [
      { peerId: 'peer-sarah-101', peerName: 'Sarah Tan', text: 'Suara jernih banget pakai RNNoise & Opus FEC!' },
      { peerId: 'peer-kenji-202', peerName: 'Kenji Sato', text: 'Delay dari Tokyo ke sini stabil di bawah 20ms.' },
      { peerId: 'peer-sarah-101', peerName: 'Sarah Tan', text: 'Live subtitles dan transkrip SRT siap diekspor kapan saja.' },
    ];
    let idx = 0;
    const emit = () => {
      if (!this.ccEnabled) return;
      const sample = samples[idx % samples.length];
      idx++;
      this.displayCaption({
        peerId: sample.peerId,
        peerName: sample.peerName,
        text: sample.text,
        language: this.ccLanguage,
        isFinal: true,
        timestampMs: Date.now(),
      });
    };
    emit();
    this.ccDemoTimer = setInterval(emit, 4500);
  }

  stopDemoCaptions() {
    if (this.ccDemoTimer) {
      clearInterval(this.ccDemoTimer);
      this.ccDemoTimer = null;
    }
  }

  displayCaption(entry) {
    if (!this.captionOverlay || !this.captionText) return;
    this.captionSpeaker.textContent = entry.peerName || 'Peserta';
    this.captionLangBadge.textContent = entry.language || this.ccLanguage;
    this.captionText.textContent = entry.text;
    this.captionOverlay.classList.remove('hidden', 'size-sm', 'size-md', 'size-lg');
    this.captionOverlay.classList.add(`size-${this.ccSize}`);
    this.captionOverlay.classList.toggle('is-interim', !entry.isFinal);

    if (this.ccHideTimer) clearTimeout(this.ccHideTimer);
    this.ccHideTimer = setTimeout(() => {
      this.captionOverlay?.classList.add('hidden');
    }, 6000);

    if (entry.isFinal && entry.text.trim()) {
      this.ccTranscript.push(entry);
      if (this.ccTranscript.length > 500) this.ccTranscript.shift();
      this.renderTranscriptList();
    }
  }

  renderTranscriptList() {
    if (!this.ccTranscriptList) return;
    if (this.ccTranscript.length === 0) {
      this.ccTranscriptList.innerHTML = '<div class="cc-empty">Belum ada transkrip.</div>';
      return;
    }
    const recent = this.ccTranscript.slice(-12);
    this.ccTranscriptList.innerHTML = recent
      .map((e) => `<div class="cc-entry"><strong>${this.escapeHTML(e.peerName)}:</strong> ${this.escapeHTML(e.text)}</div>`)
      .join('');
    this.ccTranscriptList.scrollTop = this.ccTranscriptList.scrollHeight;
  }

  downloadTranscript(ext) {
    if (this.ccTranscript.length === 0) {
      this.appendChatMessage('system', 'Transkrip masih kosong. Aktifkan CC terlebih dahulu.');
      return;
    }
    let content = '';
    if (ext === 'srt') {
      const base = this.ccTranscript[0].timestampMs;
      const fmt = (ms) => {
        const s = Math.max(0, Math.floor(ms));
        const hh = String(Math.floor(s / 3600000)).padStart(2, '0');
        const mm = String(Math.floor((s % 3600000) / 60000)).padStart(2, '0');
        const ss = String(Math.floor((s % 60000) / 1000)).padStart(2, '0');
        const mmm = String(s % 1000).padStart(3, '0');
        return `${hh}:${mm}:${ss},${mmm}`;
      };
      content =
        this.ccTranscript
          .map((e, i, arr) => {
            const start = Math.max(0, e.timestampMs - base);
            let end = start + 3000;
            if (i + 1 < arr.length) {
              const nextStart = Math.max(0, arr[i + 1].timestampMs - base);
              if (nextStart > start && nextStart < end) {
                end = Math.max(start + 500, nextStart - 50);
              }
            }
            return `${i + 1}\n${fmt(start)} --> ${fmt(end)}\n[${e.peerName}] ${e.text}`;
          })
          .join('\n\n') + '\n';
    } else {
      content =
        this.ccTranscript
          .map((e) => `[${new Date(e.timestampMs).toTimeString().slice(0, 8)}] ${e.peerName} (${e.language}): ${e.text}`)
          .join('\n') + '\n';
    }
    const blob = new Blob([content], { type: 'text/plain;charset=utf-8' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `alvio-transcript-${Date.now()}.${ext}`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 1000);
  }

  sendReaction(emoji) {
    this.spawnFloatingReaction(emoji);
    if (!this.isDemoMode && this.isInRoom) {
      this.sendSignal('data_message', {
        destination_peer_ids: [],
        payload: JSON.stringify({
          __alvio_event: 'reaction',
          emoji,
          name: this.peerNameInput.value.trim() || 'Anda',
        }),
        reliable: false,
      });
    }
  }

  spawnFloatingReaction(emoji) {
    if (!this.reactionStage) return;
    const el = document.createElement('span');
    el.className = 'floating-reaction';
    el.textContent = emoji;
    el.style.left = `${15 + Math.random() * 70}%`;
    this.reactionStage.appendChild(el);
    setTimeout(() => el.remove(), 2700);
  }

  toggleRaiseHand() {
    this.isHandRaised = !this.isHandRaised;
    this.raiseHandBtn?.classList.toggle('active', this.isHandRaised);
    if (this.raiseHandBtn) {
      this.raiseHandBtn.textContent = this.isHandRaised ? '✋ Turunkan Tangan' : '✋ Angkat Tangan';
    }
    this.setTileHandRaised(this.selfPeerId, this.isHandRaised);
    if (!this.isDemoMode && this.isInRoom) {
      this.sendSignal('data_message', {
        destination_peer_ids: [],
        payload: JSON.stringify({
          __alvio_event: 'hand',
          raised: this.isHandRaised,
          name: this.peerNameInput.value.trim() || 'Anda',
        }),
        reliable: true,
      });
    }
  }

  setTileHandRaised(peerId, raised) {
    const tile = peerId === this.selfPeerId ? this.localTile : document.getElementById(`tile-${peerId}`);
    if (!tile) return;
    let badge = tile.querySelector('.hand-raised-badge');
    if (raised) {
      if (!badge) {
        badge = document.createElement('div');
        badge.className = 'hand-raised-badge';
        badge.textContent = '✋ Angkat Tangan';
        tile.appendChild(badge);
      }
    } else if (badge) {
      badge.remove();
    }
  }

  deriveApiBaseUrl() {
    const raw = (this.serverUrlInput?.value || 'ws://localhost:7880/ws').trim();
    return raw
      .replace(/^wss:/i, 'https:')
      .replace(/^ws:/i, 'http:')
      .replace(/\/ws\/?$/i, '')
      .replace(/\/$/, '');
  }

  async toggleRecording() {
    if (!this.isInRoom) {
      this.appendChatMessage('system', 'Silakan gabung ruangan terlebih dahulu sebelum merekam.');
      return;
    }
    const format = this.recFormatSelect?.value || 'webm';
    const layout = this.recLayoutSelect?.value || 'single';
    const engine = format === 'webm' && layout === 'single' ? 'native_webm' : 'auto';
    const gridSlots = layout === 'single' ? 1 : 4;

    if (this.isDemoMode) {
      this.isRecording = !this.isRecording;
      this.toggleRecordBtn?.classList.toggle('recording', this.isRecording);
      if (this.recordActionBtn) {
        this.recordActionBtn.textContent = this.isRecording ? 'Hentikan Rekaman' : 'Mulai Rekam';
      }
      this.appendChatMessage(
        'system',
        this.isRecording
          ? `Mode Demo: Rekaman dimulai (${format.toUpperCase()} • engine=${engine} • layout=${layout}).`
          : 'Mode Demo: Rekaman dihentikan.',
      );
      return;
    }
    const base = this.deriveApiBaseUrl();
    try {
      if (!this.isRecording) {
        const roomId = this.currentRoomId || this.roomIdInput.value.trim() || 'ruang-utama';
        const rtmpUrl = format === 'rtmp' ? (this.recRtmpUrlInput?.value || '').trim() : undefined;
        if (format === 'rtmp' && !rtmpUrl) {
          this.appendChatMessage('system', 'Masukkan URL RTMP (rtmp:// atau rtmps://) terlebih dahulu.');
          return;
        }
        const resp = await fetch(`${base}/api/egress/start`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({
            room_id: roomId,
            format,
            engine,
            layout,
            grid_slots: gridSlots,
            rtmp_url: rtmpUrl,
          }),
        });
        const data = await resp.json().catch(() => ({}));
        if (!resp.ok) {
          this.appendChatMessage('system', `Gagal mulai merekam: ${data.error || `HTTP ${resp.status}`}`);
          return;
        }
        this.isRecording = true;
        this.recordingSessionId = data.session_id;
        this.toggleRecordBtn?.classList.add('recording');
        if (this.recordActionBtn) this.recordActionBtn.textContent = 'Hentikan Rekaman';
        this.appendChatMessage(
          'system',
          `Rekaman dimulai (${data.destination_path} • ${data.engine || engine} • ${data.layout || layout}).`,
        );
      } else {
        const resp = await fetch(`${base}/api/egress/stop`, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json' },
          body: JSON.stringify({ session_id: this.recordingSessionId }),
        });
        const data = await resp.json().catch(() => ({}));
        this.isRecording = false;
        this.recordingSessionId = null;
        this.toggleRecordBtn?.classList.remove('recording');
        if (this.recordActionBtn) this.recordActionBtn.textContent = 'Mulai Rekam';
        this.appendChatMessage(
          'system',
          resp.ok
            ? `Rekaman selesai disimpan: ${data.destination_path} (${data.packets_captured || 0} paket).`
            : `Gagal menghentikan rekaman: ${data.error || `HTTP ${resp.status}`}`,
        );
      }
    } catch (err) {
      this.appendChatMessage('system', `Error egress API: ${err.message || err}`);
    }
  }

  updateLocalRole(role) {
    this.peerRole = role || 'participant';
    if (this.hostRoleBadge) {
      this.hostRoleBadge.textContent =
        this.peerRole.charAt(0).toUpperCase() + this.peerRole.slice(1);
    }
  }

  switchToRoom(targetRoomId) {
    if (!targetRoomId) return;
    if (this.isDemoMode) {
      this.currentRoomId = targetRoomId;
      this.displayRoomName.textContent = targetRoomId;
      this.setStatus('connected', `Demo Mode: ${targetRoomId}`);
      this.renderBreakoutRooms();
      this.appendChatMessage('system', `Mode Demo: berpindah ke ruangan "${targetRoomId}".`);
      return;
    }
    const peerName = this.peerNameInput.value.trim() || 'Budi Developer';
    this.sendSignal('join', { room_id: targetRoomId, peer_name: peerName });
  }

  setRoomLock(locked) {
    this.roomLocked = Boolean(locked);
    if (this.isDemoMode) {
      this.appendChatMessage('system', `Mode Demo: Ruangan ${this.roomLocked ? 'dikunci' : 'dibuka'}.`);
      return;
    }
    this.sendSignal('set_room_lock', { locked: this.roomLocked });
  }

  setLobbyEnabled(enabled) {
    this.lobbyEnabled = Boolean(enabled);
    if (this.isDemoMode) {
      this.appendChatMessage('system', `Mode Demo: Lobby ${this.lobbyEnabled ? 'diaktifkan' : 'dinonaktifkan'}.`);
      return;
    }
    this.sendSignal('set_lobby_enabled', { enabled: this.lobbyEnabled });
  }

  renderWaitingPeers() {
    if (!this.lobbyWaitingList) return;
    if (this.waitingPeers.size === 0) {
      this.lobbyWaitingList.innerHTML = '<div class="host-empty">Tidak ada peserta menunggu.</div>';
      return;
    }
    this.lobbyWaitingList.innerHTML = '';
    this.waitingPeers.forEach((peer, peerId) => {
      const row = document.createElement('div');
      row.className = 'lobby-item';
      const label = document.createElement('span');
      label.textContent = peer.name || peerId;
      const actions = document.createElement('div');
      actions.className = 'lobby-item-actions';

      const approveBtn = document.createElement('button');
      approveBtn.type = 'button';
      approveBtn.className = 'fx-chip';
      approveBtn.textContent = 'Terima';
      approveBtn.addEventListener('click', () => {
        this.sendSignal('approve_waiting_peer', { target_peer_id: peerId });
        this.waitingPeers.delete(peerId);
        this.renderWaitingPeers();
      });

      const rejectBtn = document.createElement('button');
      rejectBtn.type = 'button';
      rejectBtn.className = 'fx-chip host-danger-btn';
      rejectBtn.textContent = 'Tolak';
      rejectBtn.addEventListener('click', () => {
        this.sendSignal('reject_waiting_peer', { target_peer_id: peerId, reason: 'Ditolak oleh host' });
        this.waitingPeers.delete(peerId);
        this.renderWaitingPeers();
      });

      actions.appendChild(approveBtn);
      actions.appendChild(rejectBtn);
      row.appendChild(label);
      row.appendChild(actions);
      this.lobbyWaitingList.appendChild(row);
    });
  }

  createBreakoutRooms() {
    const raw = (this.breakoutNamesInput?.value || '').trim();
    const names = raw
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    if (names.length === 0) {
      this.appendChatMessage('system', 'Masukkan minimal satu nama breakout room (pisahkan dengan koma).');
      return;
    }
    if (this.breakoutNamesInput) this.breakoutNamesInput.value = '';
    if (this.isDemoMode) {
      const base = this.parentRoomId || this.roomIdInput.value.trim() || 'ruang-utama';
      this.breakoutRooms = names.map((name, idx) => ({
        room_id: `${base}__bo_${idx + 1}`,
        name,
        parent_room_id: base,
        peer_count: 0,
      }));
      this.renderBreakoutRooms();
      this.appendChatMessage('system', `Mode Demo: ${names.length} breakout room dibuat.`);
      return;
    }
    this.sendSignal('create_breakout_rooms', { names });
  }

  renderBreakoutRooms() {
    if (!this.breakoutList) return;
    if (this.breakoutRooms.length === 0) {
      this.breakoutList.innerHTML = '<div class="host-empty">Belum ada breakout room aktif.</div>';
      return;
    }
    this.breakoutList.innerHTML = '';

    if (this.parentRoomId) {
      const mainBtn = document.createElement('button');
      mainBtn.type = 'button';
      mainBtn.className = `breakout-chip ${this.currentRoomId === this.parentRoomId ? 'active' : ''}`;
      mainBtn.textContent = `Ruang Utama (${this.parentRoomId})`;
      mainBtn.addEventListener('click', () => this.switchToRoom(this.parentRoomId));
      this.breakoutList.appendChild(mainBtn);
    }

    for (const room of this.breakoutRooms) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = `breakout-chip ${this.currentRoomId === room.room_id ? 'active' : ''}`;
      const title = document.createElement('span');
      title.textContent = room.name || room.room_id;
      const count = document.createElement('span');
      count.textContent = `${room.peer_count || 0} org`;
      btn.appendChild(title);
      btn.appendChild(count);
      btn.addEventListener('click', () => this.switchToRoom(room.room_id));
      this.breakoutList.appendChild(btn);
    }
  }

  broadcastToBreakouts() {
    const message = (this.breakoutBroadcastInput?.value || '').trim();
    if (!message) return;
    if (this.breakoutBroadcastInput) this.breakoutBroadcastInput.value = '';
    if (this.isDemoMode) {
      this.appendChatMessage('system', `📢 [Demo Host] ${message}`);
      return;
    }
    this.sendSignal('broadcast_to_breakouts', { message });
  }

  closeBreakoutRooms() {
    if (this.isDemoMode) {
      this.breakoutRooms = [];
      if (this.parentRoomId) this.currentRoomId = this.parentRoomId;
      this.displayRoomName.textContent = this.currentRoomId || this.roomIdInput.value.trim();
      this.renderBreakoutRooms();
      this.appendChatMessage('system', 'Mode Demo: Semua breakout room ditutup.');
      return;
    }
    this.sendSignal('close_breakout_rooms');
  }

  createPoll() {
    const question = (this.pollQuestionInput?.value || '').trim();
    const options = (this.pollOptionsInput?.value || '')
      .split(',')
      .map((s) => s.trim())
      .filter(Boolean);
    if (!question || options.length < 2) {
      this.appendChatMessage('system', 'Poll membutuhkan pertanyaan dan minimal 2 opsi.');
      return;
    }
    this.pollQuestionInput.value = '';
    this.pollOptionsInput.value = '';
    if (this.isDemoMode) {
      const poll = {
        id: `poll_${Date.now()}`,
        question,
        options: options.map((label, index) => ({ index, label, votes: 0 })),
        created_by_peer_id: this.selfPeerId,
        created_by_name: this.peerNameInput.value.trim() || 'Anda',
        closed: false,
        total_votes: 0,
        created_at_ms: Date.now(),
      };
      this.upsertPoll(poll);
      return;
    }
    this.sendSignal('create_poll', { question, options });
  }

  upsertPoll(poll) {
    const idx = this.polls.findIndex((p) => p.id === poll.id);
    if (idx >= 0) this.polls[idx] = poll;
    else this.polls.unshift(poll);
    this.renderPolls();
  }

  renderPolls() {
    if (this.pollCountBadge) {
      this.pollCountBadge.textContent = `${this.polls.length} Poll`;
    }
    if (!this.pollsList) return;
    if (this.polls.length === 0) {
      this.pollsList.innerHTML = '<div class="host-empty">Belum ada polling aktif di ruangan ini.</div>';
      return;
    }
    this.pollsList.innerHTML = '';
    for (const poll of this.polls) {
      const card = document.createElement('div');
      card.className = 'poll-card';
      const q = document.createElement('div');
      q.className = 'poll-question';
      q.textContent = poll.question;
      card.appendChild(q);
      const total = Math.max(0, Number(poll.total_votes || 0));
      for (const opt of poll.options || []) {
        const pct = total > 0 ? Math.round(((opt.votes || 0) / total) * 100) : 0;
        const btn = document.createElement('button');
        btn.type = 'button';
        btn.className = 'poll-option-btn';
        btn.disabled = Boolean(poll.closed);
        const bar = document.createElement('div');
        bar.className = 'poll-option-bar';
        bar.style.width = `${pct}%`;
        const lbl = document.createElement('span');
        lbl.className = 'poll-option-label';
        lbl.textContent = opt.label;
        const cnt = document.createElement('span');
        cnt.className = 'poll-option-count';
        cnt.textContent = `${opt.votes || 0} (${pct}%)`;
        btn.appendChild(bar);
        btn.appendChild(lbl);
        btn.appendChild(cnt);
        btn.addEventListener('click', () => {
          if (poll.closed) return;
          if (this.isDemoMode) {
            opt.votes = (opt.votes || 0) + 1;
            poll.total_votes = (poll.options || []).reduce((acc, o) => acc + (o.votes || 0), 0);
            this.renderPolls();
          } else {
            this.sendSignal('vote_poll', { poll_id: poll.id, option_index: opt.index });
          }
        });
        card.appendChild(btn);
      }
      const meta = document.createElement('div');
      meta.className = 'poll-meta';
      const info = document.createElement('span');
      info.textContent = `${total} suara • ${poll.closed ? 'Ditutup' : 'Aktif'}`;
      meta.appendChild(info);
      if (!poll.closed) {
        const closeBtn = document.createElement('button');
        closeBtn.type = 'button';
        closeBtn.className = 'fx-chip host-danger-btn';
        closeBtn.textContent = 'Tutup';
        closeBtn.addEventListener('click', () => {
          if (this.isDemoMode) {
            poll.closed = true;
            this.renderPolls();
          } else {
            this.sendSignal('close_poll', { poll_id: poll.id });
          }
        });
        meta.appendChild(closeBtn);
      }
      card.appendChild(meta);
      this.pollsList.appendChild(card);
    }
  }

  toggleSpotlight(peerId) {
    const next = this.spotlightPeerId === peerId ? null : peerId;
    if (this.isDemoMode) {
      this.applySpotlight(next);
    } else {
      this.sendSignal('set_spotlight', { peer_id: next });
    }
  }

  applySpotlight(peerId) {
    this.spotlightPeerId = peerId || null;
    document.querySelectorAll('.video-tile').forEach((tile) => {
      tile.classList.remove('spotlight');
      tile.querySelector('.spotlight-badge')?.remove();
      tile.querySelector('.spotlight-btn')?.classList.remove('active');
    });
    if (!this.spotlightPeerId) return;
    const safeId = String(this.spotlightPeerId).replace(/[^a-zA-Z0-9_-]/g, '');
    const tile =
      this.spotlightPeerId === this.selfPeerId
        ? this.localTile
        : document.getElementById(`tile-${safeId}`);
    if (tile) {
      tile.classList.add('spotlight');
      const badge = document.createElement('div');
      badge.className = 'spotlight-badge';
      badge.textContent = 'SPOTLIGHT';
      tile.appendChild(badge);
      tile.querySelector('.spotlight-btn')?.classList.add('active');
    }
  }

  pinMessage(text) {
    if (this.isDemoMode) {
      this.applyPinnedMessage({
        text,
        pinned_by_peer_id: this.selfPeerId,
        pinned_by_name: this.peerNameInput.value.trim() || 'Anda',
        timestamp_ms: Date.now(),
      });
    } else {
      this.sendSignal('pin_message', { text });
    }
  }

  unpinMessage() {
    if (this.isDemoMode) {
      this.applyPinnedMessage(null);
    } else {
      this.sendSignal('unpin_message');
    }
  }

  applyPinnedMessage(message) {
    this.pinnedMessage = message || null;
    if (!this.pinnedBanner || !this.pinnedText) return;
    if (!this.pinnedMessage || !this.pinnedMessage.text) {
      this.pinnedBanner.classList.add('hidden');
      this.pinnedText.textContent = '';
      return;
    }
    this.pinnedText.textContent = this.pinnedMessage.text;
    this.pinnedBanner.classList.remove('hidden');
  }

  bytesToBase64(bytes) {
    let bin = '';
    for (let i = 0; i < bytes.length; i++) bin += String.fromCharCode(bytes[i]);
    return btoa(bin);
  }

  base64ToBytes(b64) {
    const bin = atob(b64);
    const out = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
    return out;
  }

  async applyE2eePassphrase() {
    const passphrase = (this.e2eePassphraseInput?.value || '').trim();
    if (!passphrase) {
      this.disableE2ee();
      this.appendChatMessage('system', 'Masukkan passphrase untuk mengaktifkan E2EE Chat.');
      return;
    }
    if (!window.crypto?.subtle) {
      this.disableE2ee();
      this.appendChatMessage('system', 'WebCrypto API tidak tersedia (gunakan HTTPS atau localhost).');
      return;
    }
    try {
      const roomScope = this.currentRoomId || this.roomIdInput.value.trim() || 'ruang-utama';
      const enc = new TextEncoder();
      const baseKey = await window.crypto.subtle.importKey(
        'raw',
        enc.encode(passphrase),
        'PBKDF2',
        false,
        ['deriveKey'],
      );
      this.e2eeKey = await window.crypto.subtle.deriveKey(
        {
          name: 'PBKDF2',
          salt: enc.encode(`alvio-e2ee-v1:${roomScope}`),
          iterations: 100000,
          hash: 'SHA-256',
        },
        baseKey,
        { name: 'AES-GCM', length: 256 },
        false,
        ['encrypt', 'decrypt'],
      );
      const digest = await window.crypto.subtle.digest(
        'SHA-256',
        enc.encode(`fp:${roomScope}:${passphrase}`),
      );
      this.e2eeKeyId = Array.from(new Uint8Array(digest).slice(0, 4))
        .map((b) => b.toString(16).padStart(2, '0'))
        .join('');
      this.e2eeEnabled = true;
      if (this.e2eeToggle) this.e2eeToggle.checked = true;
      if (this.e2eeStatusBadge) {
        this.e2eeStatusBadge.textContent = `ON • ${this.e2eeKeyId}`;
        this.e2eeStatusBadge.classList.remove('off');
        this.e2eeStatusBadge.classList.add('on');
      }
      this.appendChatMessage('system', `E2EE Chat aktif (ID kunci: ${this.e2eeKeyId}). Server tidak dapat membaca pesan.`);
    } catch (err) {
      this.disableE2ee();
      this.appendChatMessage('system', `Gagal mengaktifkan E2EE: ${err.message || err}`);
    }
  }

  disableE2ee() {
    this.e2eeEnabled = false;
    this.e2eeKey = null;
    this.e2eeKeyId = '';
    if (this.e2eeToggle) this.e2eeToggle.checked = false;
    if (this.e2eeStatusBadge) {
      this.e2eeStatusBadge.textContent = 'OFF';
      this.e2eeStatusBadge.classList.remove('on');
      this.e2eeStatusBadge.classList.add('off');
    }
  }

  async encryptE2eeText(plaintext) {
    const iv = window.crypto.getRandomValues(new Uint8Array(12));
    const ct = await window.crypto.subtle.encrypt(
      { name: 'AES-GCM', iv },
      this.e2eeKey,
      new TextEncoder().encode(plaintext),
    );
    return {
      keyId: this.e2eeKeyId,
      ivB64: this.bytesToBase64(iv),
      ciphertextB64: this.bytesToBase64(new Uint8Array(ct)),
    };
  }

  async decryptE2eeText(ivB64, ciphertextB64) {
    const pt = await window.crypto.subtle.decrypt(
      { name: 'AES-GCM', iv: this.base64ToBytes(ivB64) },
      this.e2eeKey,
      this.base64ToBytes(ciphertextB64),
    );
    return new TextDecoder().decode(pt);
  }

  async handleEncryptedMessageReceived(payload) {
    if (!payload) return;
    const sender = payload.source_peer_name || payload.source_peer_id || 'Peserta';
    if (!this.e2eeEnabled || !this.e2eeKey) {
      this.appendChatMessage('remote', '[Pesan terenkripsi E2EE — aktifkan kunci yang sama untuk membaca]', sender, true);
      return;
    }
    try {
      const plaintext = await this.decryptE2eeText(payload.iv_b64, payload.ciphertext_b64);
      this.appendChatMessage('remote', plaintext, sender, true);
    } catch {
      this.appendChatMessage(
        'remote',
        `[Gagal dekripsi — passphrase tidak cocok (key_id: ${payload.key_id || '?'})]`,
        sender,
        true,
      );
    }
  }

  toggleWhiteboardModal(forceState) {
    if (!this.whiteboardModal) return;
    const opening = forceState !== undefined
      ? forceState
      : this.whiteboardModal.classList.contains('hidden');
    this.closeAllPopovers();
    this.whiteboardModal.classList.toggle('hidden', !opening);
    this.toggleWhiteboardBtn?.classList.toggle('active-accent', opening);
    if (opening) {
      this.redrawWhiteboard();
      if (!this.isDemoMode && this.isInRoom) {
        this.sendSignal('whiteboard_sync_request');
      }
    }
  }

  getWhiteboardCoords(event) {
    if (!this.whiteboardCanvas) return [0, 0];
    const rect = this.whiteboardCanvas.getBoundingClientRect();
    const scaleX = this.whiteboardCanvas.width / Math.max(1, rect.width);
    const scaleY = this.whiteboardCanvas.height / Math.max(1, rect.height);
    return [
      Math.round((event.clientX - rect.left) * scaleX),
      Math.round((event.clientY - rect.top) * scaleY),
    ];
  }

  bindWhiteboardCanvas() {
    if (!this.whiteboardCanvas) return;
    this.whiteboardCanvas.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      this.whiteboardCanvas.setPointerCapture?.(e.pointerId);
      const pt = this.getWhiteboardCoords(e);
      this.wbDrawing = true;
      this.wbStart = pt;
      this.wbPoints = [pt];
    });

    this.whiteboardCanvas.addEventListener('pointermove', (e) => {
      if (!this.wbDrawing) return;
      e.preventDefault();
      const pt = this.getWhiteboardCoords(e);
      if (this.wbTool === 'rect' || this.wbTool === 'circle') {
        this.redrawWhiteboard();
        this.renderWhiteboardPreview(this.wbTool, this.wbStart, pt);
      } else {
        this.wbPoints.push(pt);
        this.redrawWhiteboard();
        this.renderWhiteboardStroke({
          color: this.wbTool === 'eraser' ? '#0b1120' : this.wbColor,
          width: this.wbTool === 'highlighter' ? this.wbWidth * 3 : this.wbTool === 'eraser' ? this.wbWidth * 4 : this.wbWidth,
          alpha: this.wbTool === 'highlighter' ? 0.35 : 1,
          points: this.wbPoints,
        });
      }
    });

    const finish = (e) => {
      if (!this.wbDrawing) return;
      this.wbDrawing = false;
      const endPt = this.getWhiteboardCoords(e);
      if (this.wbTool === 'rect' || this.wbTool === 'circle') {
        if (this.wbStart) {
          this.emitWhiteboardOp(this.wbTool, {
            color: this.wbColor,
            width: this.wbWidth,
            from: this.wbStart,
            to: endPt,
          });
        }
      } else if (this.wbPoints.length >= 2) {
        this.emitWhiteboardOp('stroke', {
          color: this.wbTool === 'eraser' ? '#0b1120' : this.wbColor,
          width: this.wbTool === 'highlighter' ? this.wbWidth * 3 : this.wbTool === 'eraser' ? this.wbWidth * 4 : this.wbWidth,
          alpha: this.wbTool === 'highlighter' ? 0.35 : 1,
          points: this.wbPoints.slice(),
        });
      }
      this.wbPoints = [];
      this.wbStart = null;
    };

    this.whiteboardCanvas.addEventListener('pointerup', finish);
    this.whiteboardCanvas.addEventListener('pointercancel', finish);
  }

  emitWhiteboardOp(kind, payload) {
    const opId = `wb_${this.selfPeerId}_${Date.now()}_${++this.wbOpSeq}`;
    const op = {
      id: opId,
      peer_id: this.selfPeerId,
      kind,
      payload,
      timestamp_ms: Date.now(),
    };
    this.applyWhiteboardOp(op);
    if (!this.isDemoMode && this.isInRoom) {
      this.sendSignal('whiteboard_update', { op_id: opId, kind, payload });
      if (this.wbStatusBadge) this.wbStatusBadge.textContent = `Live Sync (${this.wbOps.length} op)`;
    } else if (this.wbStatusBadge) {
      this.wbStatusBadge.textContent = `Demo Offline (${this.wbOps.length} op)`;
    }
  }

  applyWhiteboardOp(op) {
    if (!op) return;
    if (op.kind === 'clear') {
      this.wbOps = [];
      this.redrawWhiteboard();
      return;
    }
    if (op.kind === 'undo') {
      for (let i = this.wbOps.length - 1; i >= 0; i--) {
        if (this.wbOps[i].peer_id === op.peer_id) {
          this.wbOps.splice(i, 1);
          break;
        }
      }
      this.redrawWhiteboard();
      return;
    }
    this.wbOps.push(op);
    if (this.wbOps.length > 500) this.wbOps.shift();
    this.redrawWhiteboard();
  }

  undoWhiteboard() {
    this.emitWhiteboardOp('undo', {});
  }

  clearWhiteboard() {
    this.emitWhiteboardOp('clear', {});
  }

  renderWhiteboardStroke(payload) {
    const ctx = this.wbCtx;
    const pts = payload?.points || [];
    if (!ctx || pts.length < 2) return;
    ctx.save();
    ctx.globalAlpha = payload?.alpha ?? 1;
    ctx.strokeStyle = payload?.color || '#00e5ff';
    ctx.lineWidth = payload?.width || 3;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.beginPath();
    ctx.moveTo(pts[0][0], pts[0][1]);
    for (let i = 1; i < pts.length; i++) ctx.lineTo(pts[i][0], pts[i][1]);
    ctx.stroke();
    ctx.restore();
  }

  renderWhiteboardPreview(kind, from, to) {
    const ctx = this.wbCtx;
    if (!ctx || !from || !to) return;
    ctx.save();
    ctx.strokeStyle = this.wbColor;
    ctx.lineWidth = this.wbWidth;
    if (kind === 'rect') {
      ctx.strokeRect(from[0], from[1], to[0] - from[0], to[1] - from[1]);
    } else if (kind === 'circle') {
      const r = Math.hypot(to[0] - from[0], to[1] - from[1]);
      ctx.beginPath();
      ctx.arc(from[0], from[1], r, 0, Math.PI * 2);
      ctx.stroke();
    }
    ctx.restore();
  }

  redrawWhiteboard() {
    const ctx = this.wbCtx;
    const canvas = this.whiteboardCanvas;
    if (!ctx || !canvas) return;
    ctx.save();
    ctx.fillStyle = '#0b1120';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.restore();

    for (const op of this.wbOps) {
      const p = op.payload || {};
      if (op.kind === 'stroke') {
        this.renderWhiteboardStroke(p);
      } else if (op.kind === 'line' && p.from && p.to) {
        ctx.save();
        ctx.strokeStyle = p.color || '#00e5ff';
        ctx.lineWidth = p.width || 3;
        ctx.beginPath();
        ctx.moveTo(p.from[0], p.from[1]);
        ctx.lineTo(p.to[0], p.to[1]);
        ctx.stroke();
        ctx.restore();
      } else if (op.kind === 'rect' && p.from && p.to) {
        ctx.save();
        ctx.strokeStyle = p.color || '#00e5ff';
        ctx.lineWidth = p.width || 3;
        ctx.strokeRect(p.from[0], p.from[1], p.to[0] - p.from[0], p.to[1] - p.from[1]);
        ctx.restore();
      } else if (op.kind === 'circle' && p.from && p.to) {
        const r = Math.hypot(p.to[0] - p.from[0], p.to[1] - p.from[1]);
        ctx.save();
        ctx.strokeStyle = p.color || '#00e5ff';
        ctx.lineWidth = p.width || 3;
        ctx.beginPath();
        ctx.arc(p.from[0], p.from[1], r, 0, Math.PI * 2);
        ctx.stroke();
        ctx.restore();
      } else if (op.kind === 'text' && p.text) {
        ctx.save();
        ctx.fillStyle = p.color || '#f8fafc';
        ctx.font = `600 ${Math.max(14, (p.width || 3) * 5)}px Inter, sans-serif`;
        ctx.fillText(String(p.text), p.x || 20, p.y || 40);
        ctx.restore();
      }
    }
  }

  exportWhiteboardPng() {
    if (!this.whiteboardCanvas) return;
    const a = document.createElement('a');
    a.href = this.whiteboardCanvas.toDataURL('image/png');
    a.download = `alvio-whiteboard-${Date.now()}.png`;
    a.click();
  }
}

window.addEventListener('DOMContentLoaded', () => {
  window.alvioApp = new AlvioDemoApp();
});
