// plugins/jiglimit/jiglimit-processor.js
//
// The AudioWorklet processor for JigLimit. The module does the limiting; this
// copies audio in and out, passes changed parameters, reports latency when a
// setting moves it, and about ten times a second posts the meters for the
// plugin's own interface (messaging.md section 2.4). Nothing in process()
// allocates: the latency message, the snapshot and the views on WebAssembly
// memory exist before ready.

// Index order agreed with src/lib.rs (mod param) and profile.json paramIndex.
// tests/jiglimit.test.js checks all three agree.
const PARAMS = [
  { name: 'drive', defaultValue: 0, minValue: 0, maxValue: 24 },
  { name: 'ceiling', defaultValue: -1, minValue: -12, maxValue: 0 },
  { name: 'release', defaultValue: 100, minValue: 1, maxValue: 1000 },
  { name: 'lookahead', defaultValue: 2, minValue: 1, maxValue: 10 },
  { name: 'link', defaultValue: 100, minValue: 0, maxValue: 100 },
  { name: 'clip_mode', defaultValue: 0, minValue: 0, maxValue: 2 },
  { name: 'clip_level', defaultValue: 2, minValue: 0, maxValue: 12 },
  { name: 'oversampling', defaultValue: 1, minValue: 0, maxValue: 2 },
  { name: 'dither', defaultValue: 0, minValue: 0, maxValue: 2 },
  { name: 'noise_shaping', defaultValue: 0, minValue: 0, maxValue: 1 }
]
const NAMES = PARAMS.map(p => p.name)
const REQUIRED_EXPORTS = ['jig_init', 'jig_process', 'jig_input_ptr', 'jig_output_ptr', 'jig_set_param',
  'jig_max_frames', 'jig_latency', 'jig_take_readings', 'jig_readings_ptr', 'jig_readings_count', 'memory']
const SNAPSHOTS_PER_SECOND = 10

class JigLimitProcessor extends AudioWorkletProcessor {
  static get parameterDescriptors () {
    return PARAMS.map(p => ({ ...p, automationRate: 'k-rate' }))
  }

  constructor (options) {
    super(options)
    this.ready = false
    this.exports = null
    this.inputViews = [null, null]
    this.outputViews = [null, null]
    this.readingsView = null
    this.maxFrames = 0
    this.framesPerSnapshot = 4800
    this.framesSinceSnapshot = 0
    this.lastValues = new Float32Array(NAMES.length).fill(NaN)
    this.snapshot = null
    this.latency = 0
    this.latencyMessage = { type: 'latency', latencyFrames: 0, fromFrame: 0 }
    this.port.onmessage = event => this.handle(event.data)
  }

  handle (message) {
    if (message?.type !== 'init') return
    try {
      const rate = message.sampleRate ?? sampleRate
      this.instantiate(message.module, rate)
      this.ready = true
      this.port.postMessage({ type: 'ready', latencyFrames: this.latency, tailFrames: this.latency })
    } catch (error) {
      this.port.postMessage({
        type: 'error', phase: 'instantiate', fatal: true, message: String(error?.message ?? error)
      })
    }
  }

  instantiate (moduleBytes, rate) {
    if (!moduleBytes) throw new Error('init carried no WebAssembly bytes')
    // Compiled synchronously here: a compiled Module cannot be posted into a
    // worklet (contract section 3.3).
    const instance = new WebAssembly.Instance(new WebAssembly.Module(moduleBytes), {})
    const exports = instance.exports
    for (const name of REQUIRED_EXPORTS) {
      if (!(name in exports)) throw new Error(`the module does not export ${name}`)
    }
    exports.jig_init(rate)
    // The module starts at the profile's defaults; so does lastValues, so the
    // latency reported with ready is the one the first quantum runs at.
    for (let i = 0; i < PARAMS.length; i++) this.lastValues[i] = PARAMS[i].defaultValue
    this.latency = exports.jig_latency()
    const maxFrames = exports.jig_max_frames()
    const buffer = exports.memory.buffer
    for (let channel = 0; channel < 2; channel++) {
      this.inputViews[channel] = new Float32Array(buffer, exports.jig_input_ptr(channel), maxFrames)
      this.outputViews[channel] = new Float32Array(buffer, exports.jig_output_ptr(channel), maxFrames)
    }
    const count = exports.jig_readings_count()
    this.readingsView = new Float32Array(buffer, exports.jig_readings_ptr(), count)
    // One object, posted again each time: the structured clone copies it.
    this.snapshot = { type: 'plugin', payload: { readings: new Float32Array(count) } }
    this.framesPerSnapshot = Math.round(rate / SNAPSHOTS_PER_SECOND)
    this.exports = exports
    this.maxFrames = maxFrames
  }

  process (inputs, outputs, parameters) {
    const output = outputs[0]
    if (!output || output.length === 0) return true
    if (!this.ready) {
      for (let c = 0; c < output.length; c++) output[c].fill(0)
      return true
    }

    let changed = false
    for (let i = 0; i < NAMES.length; i++) {
      const values = parameters[NAMES[i]]
      if (!values) continue
      const value = values[values.length - 1]
      if (value !== this.lastValues[i]) {
        this.exports.jig_set_param(i, value)
        this.lastValues[i] = value
        changed = true
      }
    }
    // Lookahead, and oversampling while the clipper is on, move the latency.
    // The change applies from this quantum's first frame, named in the
    // host's stream position (latency.md section 2).
    if (changed) {
      const latency = this.exports.jig_latency()
      if (latency !== this.latency) {
        this.latency = latency
        this.latencyMessage.latencyFrames = latency
        this.latencyMessage.fromFrame = currentFrame
        this.port.postMessage(this.latencyMessage)
      }
    }

    const input = inputs[0]
    const total = output[0].length
    // A host quantum larger than the module's maximum is processed in
    // sub-blocks, never truncated (module-abi.md).
    for (let offset = 0; offset < total; offset += this.maxFrames) {
      const frames = Math.min(this.maxFrames, total - offset)
      for (let channel = 0; channel < 2; channel++) {
        const view = this.inputViews[channel]
        // A mono input is limited in both channels; a disconnected one is silence.
        const source = input && input.length > 0 ? input[Math.min(channel, input.length - 1)] : null
        if (source) view.set(source.subarray(offset, offset + frames))
        else view.fill(0, 0, frames)
      }
      this.exports.jig_process(frames)
      for (let channel = 0; channel < output.length; channel++) {
        output[channel].set(this.outputViews[Math.min(channel, 1)].subarray(0, frames), offset)
      }
    }

    this.framesSinceSnapshot += total
    if (this.framesSinceSnapshot >= this.framesPerSnapshot) {
      this.framesSinceSnapshot -= this.framesPerSnapshot
      this.exports.jig_take_readings()
      const payload = this.snapshot.payload
      payload.readings.set(this.readingsView)
      this.port.postMessage(this.snapshot)
    }
    return true
  }
}

registerProcessor('jiglimit', JigLimitProcessor)
