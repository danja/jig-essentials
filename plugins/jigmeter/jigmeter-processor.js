// plugins/jigmeter/jigmeter-processor.js
//
// The AudioWorklet processor for JigMeter. Audio passes through the module
// untouched; about ten times a second the module's readings are copied into
// one preallocated snapshot and posted for the plugin's own interface
// (messaging.md section 2.4). Nothing in process() allocates: the snapshot,
// its readings array and the views on WebAssembly memory exist before ready.

// Index order agreed with src/lib.rs (mod param) and profile.json paramIndex.
// tests/jigmeter.test.js checks all three agree.
const PARAMS = [
  { name: 'reset', defaultValue: 0, minValue: 0, maxValue: 1 },
  { name: 'target', defaultValue: 0, minValue: 0, maxValue: 3 }
]
const NAMES = PARAMS.map(p => p.name)
const TARGET = 1
const REQUIRED_EXPORTS = ['jig_init', 'jig_process', 'jig_input_ptr', 'jig_output_ptr', 'jig_set_param',
  'jig_max_frames', 'jig_take_readings', 'jig_readings_ptr', 'jig_readings_count', 'memory']
const SNAPSHOTS_PER_SECOND = 10

class JigMeterProcessor extends AudioWorkletProcessor {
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
    this.port.onmessage = event => this.handle(event.data)
  }

  handle (message) {
    if (message?.type !== 'init') return
    try {
      const rate = message.sampleRate ?? sampleRate
      this.instantiate(message.module, rate)
      this.ready = true
      this.port.postMessage({ type: 'ready', latencyFrames: 0, tailFrames: 0 })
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
    const maxFrames = exports.jig_max_frames()
    const buffer = exports.memory.buffer
    for (let channel = 0; channel < 2; channel++) {
      this.inputViews[channel] = new Float32Array(buffer, exports.jig_input_ptr(channel), maxFrames)
      this.outputViews[channel] = new Float32Array(buffer, exports.jig_output_ptr(channel), maxFrames)
    }
    const count = exports.jig_readings_count()
    this.readingsView = new Float32Array(buffer, exports.jig_readings_ptr(), count)
    // One object, posted again each time: the structured clone copies it.
    this.snapshot = { type: 'plugin', payload: { readings: new Float32Array(count), target: 0 } }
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

    for (let i = 0; i < NAMES.length; i++) {
      const values = parameters[NAMES[i]]
      if (!values) continue
      const value = values[values.length - 1]
      if (value !== this.lastValues[i]) {
        this.exports.jig_set_param(i, value)
        this.lastValues[i] = value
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
        // A mono input is measured in both channels; a disconnected one is silence.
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
      payload.target = this.lastValues[TARGET]
      this.port.postMessage(this.snapshot)
    }
    return true
  }
}

registerProcessor('jigmeter', JigMeterProcessor)
