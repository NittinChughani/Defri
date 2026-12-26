// Pass mono PCM to the UI in small blocks. No audio goes to the output.
class DefriInput extends AudioWorkletProcessor {
  constructor() {
    super();
    this.block = new Int16Array(1024);
    this.n = 0;
  }
  process(inputs) {
    const samples = inputs[0]?.[0];
    if (samples)
      for (const x of samples) {
        this.block[this.n++] = Math.round(Math.max(-1, Math.min(1, x)) * 32767);
        if (this.n === this.block.length) {
          this.port.postMessage(this.block, [this.block.buffer]);
          this.block = new Int16Array(1024);
          this.n = 0;
        }
      }
    return true;
  }
}
registerProcessor("defri-input", DefriInput);
