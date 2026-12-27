
// The window's side of a voice call: microphone, sound and the orb. The
// microphone and the model's voice travel over WebRTC straight to OpenAI. DSH
// turns the offer into a call, so this script makes no request of its own.
//
// Commands arrive as JSON through `dshVoice.send`, and events leave as JSON:
//   start {call, accent, reduce}   -> offer {sdp}, then live, or failed {code}
//   answer {call, sdp}, refused {call}
//   stop                           -> ended
//   mic {on}, sound {on}, status {working, closing}
//   sample {id, audio}, hush       -> sample {id, state: playing|ended|failed}
// While a call runs it also sends mode {mode} and playback {state}. `ready`
// comes first, once someone listens.
//
// Safari on a phone gives the microphone and sound only inside the tap that asks
// for them, and both `start` and `sample` come later. `prime` and `unlock` are
// called in the tap itself, and the next `start` or `sample` goes on with that.
const ICE_WAIT_MS = 3_000
/** How long a microphone waits for the call it was asked for. */
const PRIMED_MS = 20_000
/** Ten milliseconds of silence. */
const SILENCE = 'data:audio/wav;base64,UklGRnQAAABXQVZFZm10IBAAAAABAAEAQB8AAEAfAAABAAgAZGF0YVAAAACAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgA=='

const waitForCandidates = connection => new Promise(resolve => {
  if (connection.iceGatheringState === 'complete') { resolve(); return }
  const done = () => { clearTimeout(timer); connection.removeEventListener('icegatheringstatechange', check); resolve() }
  const check = () => { if (connection.iceGatheringState === 'complete') done() }
  const timer = setTimeout(done, ICE_WAIT_MS)
  connection.addEventListener('icegatheringstatechange', check)
})

/** Two short soft tones: rising when a call starts, falling when it ends. */
const chime = (context, frequencies) => {
  try {
    const now = context.currentTime
    frequencies.forEach((frequency, index) => {
      const tone = context.createOscillator()
      const gain = context.createGain()
      const start = now + index * 0.11
      tone.type = 'sine'
      tone.frequency.value = frequency
      gain.gain.setValueAtTime(0, start)
      gain.gain.linearRampToValueAtTime(0.07, start + 0.02)
      gain.gain.exponentialRampToValueAtTime(0.0001, start + 0.16)
      tone.connect(gain).connect(context.destination)
      tone.start(start)
      tone.stop(start + 0.18)
    })
  } catch { /* a missing chime is not a failed call */ }
}

/** Loudness of an analyser as 0..1 (the root mean square of the waveform, lifted so quiet speech still moves the orb). */
const loudness = (analyser, buffer) => {
  if (!analyser) return 0
  analyser.getByteTimeDomainData(buffer)
  let sum = 0
  for (const value of buffer) { const centred = (value - 128) / 128; sum += centred * centred }
  return Math.min(1, Math.sqrt(sum / buffer.length) * 3.2)
}

const capability = () => {
  if (window.isSecureContext === false) return 'voice-insecure'
  if (typeof navigator.mediaDevices?.getUserMedia !== 'function') return 'voice-no-microphone'
  if (typeof window.RTCPeerConnection !== 'function') return 'voice-no-webrtc'
  return undefined
}

const askForMicrophone = () => navigator.mediaDevices.getUserMedia({ audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true } })

const openSound = () => {
  const AudioContextClass = window.AudioContext ?? window.webkitAudioContext
  const context = AudioContextClass ? new AudioContextClass() : undefined
  // Safari leaves this unanswered while it allows no sound, so nothing waits for it.
  context?.resume().catch(() => {})
  return context
}

const letGo = capture => {
  capture?.stream.then(stream => stream.getTracks().forEach(track => track.stop()), () => {})
  capture?.context?.close().catch(() => {})
}

let primed
const prime = on => {
  const last = primed
  if (on && (last || capability())) return
  clearTimeout(last?.timer)
  primed = undefined
  letGo(last)
  if (!on) return
  const own = primed = { context: openSound(), stream: askForMicrophone() }
  own.stream.catch(() => {})
  own.timer = setTimeout(() => { if (primed === own) prime(false) }, PRIMED_MS)
}

/** What `prime` asked for, or the microphone asked for now. */
const capture = () => {
  const own = primed ?? { stream: askForMicrophone() }
  clearTimeout(own.timer)
  primed = undefined
  return own
}

const page = window.webkit?.messageHandlers?.dshBridge
let listener = page ? event => page.postMessage(event) : undefined
const tell = event => { listener?.(JSON.stringify(event)) }

let seat
let current

/** The orb and the rules that follow the loudness, for as long as the call is live. */
const watchLevels = (call, levels, { accent, reduce }) => {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 240
  canvas.setAttribute('aria-hidden', 'true')
  Object.assign(canvas.style, { position: 'absolute', inset: '0', display: 'block', width: '100%', height: '100%', opacity: '0', transition: reduce ? 'none' : 'opacity .5s ease' })
  seat?.append(canvas)
  const painter = createOrb(canvas, accent)
  const started = performance.now()
  let frame
  const draw = () => {
    painter?.draw((performance.now() - started) / 1000, { ...levels(), working: call.working, reduce })
    frame = requestAnimationFrame(draw)
  }
  draw()
  canvas.getBoundingClientRect()
  canvas.style.opacity = '1'
  let mode = ''
  let closeSince = 0
  let quietSince = 0
  // A timer, because a covered window draws no frames and the call must still end.
  const timer = setInterval(() => {
    const { mic, assistant } = levels()
    const next = assistant > 0.05 ? 'speaking' : mic > 0.05 ? 'listening' : 'idle'
    if (next !== mode) { mode = next; tell({ type: 'mode', call: call.id, mode }) }
    if (!call.closing) return
    // DSH asked to end the call: let the voice finish speaking first, then hang up.
    const now = performance.now()
    closeSince ||= now
    if (assistant > 0.03) quietSince = 0
    else quietSince ||= now
    if (now - closeSince > 15_000 || (now - closeSince > 1_800 && now - quietSince > 1_300)) call.stop()
  }, 50)
  return () => {
    clearInterval(timer)
    canvas.style.opacity = '0'
    setTimeout(() => { cancelAnimationFrame(frame); painter?.dispose(); canvas.remove() }, 500)
  }
}

const open = async options => {
  current?.stop()
  let connection, stream, sound, context, unwatch, settle
  const call = current = { id: options.call, working: false, closing: false, over: false, live: false }
  const say = (type, more) => tell({ type, call: call.id, ...more })
  const answer = new Promise((resolve, reject) => { settle = { resolve, reject } })
  answer.catch(() => {})
  call.settle = settle
  const release = () => {
    unwatch?.()
    stream?.getTracks().forEach(track => track.stop())
    if (sound) sound.srcObject = null
    try { connection?.close() } catch { /* already closed */ }
  }
  const aborted = () => { if (call.over) throw Object.assign(new Error('The call was stopped'), { code: 'stopped' }) }
  call.stop = () => {
    if (call.over) return
    call.over = true
    if (current === call) current = undefined
    settle.reject(new Error('The call was stopped'))
    if (context && call.live) chime(context, [740, 520])
    release()
    setTimeout(() => { void context?.close().catch(() => {}) }, 600)
    say('ended')
  }
  try {
    const unsupported = capability()
    if (unsupported) throw Object.assign(new Error('Voice is not supported in this environment'), { code: unsupported })
    try { connection = new RTCPeerConnection() }
    catch { throw Object.assign(new Error('WebRTC could not initialize'), { code: 'voice-no-webrtc' }) }
    const captured = capture()
    context = captured.context
    stream = await captured.stream
    if (call.over) stream.getTracks().forEach(track => track.stop())
    aborted()
    sound = new Audio()
    sound.autoplay = true
    context ??= openSound()
    context?.resume().catch(() => {})
    const analysers = { mic: undefined, assistant: undefined }
    const watch = (name, source) => {
      if (!context) return
      try {
        const analyser = context.createAnalyser()
        analyser.fftSize = 512
        context.createMediaStreamSource(source).connect(analyser)
        analysers[name] = analyser
      } catch { /* the call works without the moving orb */ }
    }
    watch('mic', stream)
    connection.ontrack = event => { sound.srcObject = event.streams[0]; watch('assistant', event.streams[0]) }
    for (const track of stream.getTracks()) connection.addTrack(track, stream)
    connection.createDataChannel('oai-events')
    for (const state of ['playing', 'waiting']) sound.addEventListener(state, () => { if (!call.over) say('playback', { state }) })
    connection.addEventListener('connectionstatechange', () => { if (['failed', 'disconnected', 'closed'].includes(connection.connectionState)) call.stop() })
    await connection.setLocalDescription(await connection.createOffer())
    await waitForCandidates(connection)
    aborted()
    say('offer', { sdp: connection.localDescription.sdp })
    await connection.setRemoteDescription({ type: 'answer', sdp: await answer })
    aborted()
    call.live = true
    if (context) chime(context, [520, 740])
    const buffers = { mic: new Uint8Array(512), assistant: new Uint8Array(512) }
    let muted = false
    // Both media directions stay open. The voice service handles turn-taking; levels only drive the orb.
    call.mic = on => { muted = !on; for (const track of stream.getAudioTracks()) track.enabled = on }
    call.sound = on => { sound.muted = !on }
    unwatch = watchLevels(call, () => ({ mic: muted ? 0 : loudness(analysers.mic, buffers.mic), assistant: loudness(analysers.assistant, buffers.assistant) }), options)
    say('live')
  } catch (error) {
    prime(false)
    // A call that was stopped has already said so.
    if (call.over) { release(); return }
    call.over = true
    if (current === call) current = undefined
    release()
    void context?.close().catch(() => {})
    say('failed', { code: typeof error?.code === 'string' ? error.code : error?.name ?? '' })
  }
}

let unlocked
const unlock = () => {
  unlocked = new Audio(SILENCE)
  unlocked.play().catch(() => {})
}

let clip
const play = async ({ id, audio }) => {
  clip?.pause()
  const own = clip = unlocked ?? new Audio()
  unlocked = undefined
  own.src = audio
  const say = state => { if (clip === own) tell({ type: 'sample', id, state }) }
  own.onended = () => say('ended')
  own.onerror = () => say('failed')
  try { await own.play(); say('playing') } catch { say('failed') }
}

const commands = {
  start: command => { void open(command) },
  answer: ({ call, sdp }) => { if (current?.id === call) current.settle.resolve(sdp) },
  refused: ({ call }) => { if (current?.id === call) current.settle.reject(new Error('The call was refused')) },
  stop: () => { current?.stop() },
  mic: ({ on }) => { current?.mic?.(on) },
  sound: ({ on }) => { current?.sound?.(on) },
  status: ({ working, closing }) => { if (current) Object.assign(current, { working, closing }) },
  sample: command => { void play(command) },
  hush: () => { clip?.pause(); clip = undefined },
}

window.dshVoice = Object.freeze({
  send: text => { const command = JSON.parse(text); commands[command.op]?.(command) },
  /** Draw the orb in `element` and report to `next` until either is replaced. */
  attach: (element, next) => { seat = element; listener = next; if (next) tell({ type: 'ready' }) },
  prime,
  unlock,
})

if (page) {
  seat = document.body
  tell({ type: 'ready' })
}
