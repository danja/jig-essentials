// plugins/jigutil/jigutil-processor.js
//
// The AudioWorklet processor for JigUtil. Copies audio into the module's
// buffers, pushes changed parameters, and copies the result out. Nothing in
// process() allocates: the parameter names and indices are fixed arrays built
// once, and the views on WebAssembly memory are taken before ready is posted.

// Index order agreed with src/lib.rs (mod param) and profile.json paramIndex.
// tests/jigutil.test.js checks all three agree.
const PARAMS = [
  { name: 'gain', defaultValue: 0, minValue: -48, maxValue: 24 },
  { name: 'pan', defaultValue: 0, minValue: -1, maxValue: 1 },
  { name: 'pan_law', defaultValue: 0, minValue: 0, maxValue: 2 },
  { name: 'width', defaultValue: 100, minValue: 0, maxValue: 200 },
  { name: 'invert_left', defaultValue: 0, minValue: 0, maxValue: 1 },
  { name: 'invert_right', defaultValue: 0, minValue: 0, maxValue: 1 },
  { name: 'swap', defaultValue: 0, minValue: 0, maxValue: 1 },
  { name: 'dc_filter', defaultValue: 0, minValue: 0, maxValue: 1 },
  { name: 'delay', defaultValue: 0, minValue: 0, maxValue: 50 }
]
const NAMES = PARAMS.map(p => p.name)
const REQUIRED_EXPORTS = ['jig_init', 'jig_process', 'jig_input_ptr', 'jig_output_ptr',
  'jig_set_param', 'jig_max_frames', 'memory']
const MAX_DELAY_SECONDS = 0.05

class JigUtilProcessor extends AudioWorkletProcessor {
  static get parameterDescriptors () {
    return PARAMS.map(p => ({ ...p, automationRate: 'k-rate' }))
  }

  constructor (options) {
    super(options)
    this.ready = false
    this.exports = null
    this.inputViews = [null, null]
    this.outputViews = [null, null]
    this.maxFrames = 0
    this.lastValues = new Float32Array(NAMES.length).fill(NaN)
    this.port.onmessage = event => this.handle(event.data)
  }

  handle (message) {
    if (message?.type !== 'init') return
    try {
      const rate = message.sampleRate ?? sampleRate
      this.instantiate(message.module, rate)
      this.ready = true
      // The delay is a deliberate offset, not latency: it is not compensated,
      // but a host should keep rendering for that long after input stops.
      this.port.postMessage({ type: 'ready', latencyFrames: 0, tailFrames: Math.ceil(MAX_DELAY_SECONDS * rate) })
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
        // A mono input feeds both channels; a disconnected one is silence.
        const source = input && input.length > 0 ? input[Math.min(channel, input.length - 1)] : null
        if (source) view.set(source.subarray(offset, offset + frames))
        else view.fill(0, 0, frames)
      }
      this.exports.jig_process(frames)
      for (let channel = 0; channel < output.length; channel++) {
        output[channel].set(this.outputViews[Math.min(channel, 1)].subarray(0, frames), offset)
      }
    }
    return true
  }
}

registerProcessor('jigutil', JigUtilProcessor)
