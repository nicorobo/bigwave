import init, {
  WasmRenderer,
  WasmFftCache,
  loadAudioBytesFull,
} from './pkg/bigwave.js';

// ── State ──────────────────────────────────────────────────────────────────
const state = {
  renderer: null,
  audioBuffer: null,
  fftCache: null,

  // Analysis params (debounced recompute)
  fftSize: 2048,
  hopSize: 512,
  windowFn: 'hann',
  melBands: 128,
  melFreqMin: 20.0,
  melFreqMax: 0.0,

  // Render params (instant)
  mode: 'spectrogram',
  waveformStyle: 'mirrored',
  waveformFraction: 0.20,
  colormap: 'viridis',
  normStrategy: 'log_db',
  normRefMag: 1.0,
  normFloorDb: -80.0,

  // Viewport (NaN = full)
  timeStart: NaN,
  timeEnd: NaN,
  freqStart: NaN,
  freqEnd: NaN,

  // Pan drag state
  _dragStartX: null,
  _dragTimeStart: null,
  _dragTimeEnd: null,

  timing: { load: null, analysis: null, render: null },
};

// ── DOM refs ───────────────────────────────────────────────────────────────
const canvas      = document.getElementById('viz-canvas');
const dropZone    = document.getElementById('drop-zone');
const overlay     = document.getElementById('overlay');
const overlayMsg  = document.getElementById('overlay-msg');
const errorToast  = document.getElementById('error-toast');

// ── Helpers ────────────────────────────────────────────────────────────────
function showOverlay(msg) {
  overlayMsg.textContent = msg;
  overlay.classList.remove('hidden');
}

function hideOverlay() {
  overlay.classList.add('hidden');
}

let errorTimer = null;
function showError(msg) {
  errorToast.textContent = msg;
  errorToast.classList.remove('hidden');
  clearTimeout(errorTimer);
  errorTimer = setTimeout(() => errorToast.classList.add('hidden'), 5000);
}

// Query WebGL2 max texture size once so we never exceed it when scaling by DPR.
// Falls back to 2048 (the WebGL2 minimum guarantee) if the query fails.
const MAX_TEXTURE_DIM = (() => {
  try {
    const gl = document.createElement('canvas').getContext('webgl2');
    if (!gl) return 2048;
    const max = gl.getParameter(gl.MAX_TEXTURE_SIZE);
    gl.getExtension('WEBGL_lose_context')?.loseContext();
    return max || 2048;
  } catch { return 2048; }
})();

// ── Canvas sizing ──────────────────────────────────────────────────────────
function resizeCanvas() {
  const wrap = canvas.parentElement;
  const rect = wrap.getBoundingClientRect();
  const dpr  = window.devicePixelRatio || 1;
  const w = Math.min(MAX_TEXTURE_DIM, Math.max(1, Math.floor(rect.width  * dpr)));
  const h = Math.min(MAX_TEXTURE_DIM, Math.max(1, Math.floor(rect.height * dpr)));

  if (canvas.width === w && canvas.height === h) return;

  canvas.width  = w;
  canvas.height = h;
  canvas.style.width  = rect.width  + 'px';
  canvas.style.height = rect.height + 'px';

  if (state.renderer) {
    state.renderer.resize(w, h);
    render();
  }
}

// ── Render ─────────────────────────────────────────────────────────────────
function render() {
  const { renderer, fftCache, audioBuffer } = state;
  if (!renderer || !fftCache || !audioBuffer) return;

  const t0 = performance.now();
  try {
    renderer.renderFull(
      fftCache, audioBuffer,
      state.mode,
      state.waveformStyle,
      state.waveformFraction,
      state.colormap,
      state.normStrategy,
      state.normRefMag,
      state.normFloorDb,
      isNaN(state.timeStart) ? NaN : state.timeStart,
      isNaN(state.timeEnd)   ? NaN : state.timeEnd,
      isNaN(state.freqStart) ? NaN : state.freqStart,
      isNaN(state.freqEnd)   ? NaN : state.freqEnd,
    );
  } catch (e) {
    showError('Render error: ' + e.message);
    return;
  }
  state.timing.render = performance.now() - t0;
  updatePerfPanel();
}

// ── Analysis recompute (sync — blocks briefly on long files) ───────────────
function recompute() {
  if (!state.audioBuffer) return;
  showOverlay('Computing…');

  // Yield to allow overlay paint before blocking
  requestAnimationFrame(() => {
    const t0 = performance.now();
    try {
      state.fftCache = WasmFftCache.computeFull(
        state.audioBuffer,
        state.fftSize,
        state.hopSize,
        state.melBands,
        state.windowFn,
        state.melFreqMin,
        state.melFreqMax,
      );
    } catch (e) {
      hideOverlay();
      showError('Analysis error: ' + e.message);
      return;
    }
    state.timing.analysis = performance.now() - t0;
    hideOverlay();
    updateViewportBounds();
    render();
  });
}

// Debounce helper
function debounce(fn, ms) {
  let timer;
  return (...args) => {
    clearTimeout(timer);
    timer = setTimeout(() => fn(...args), ms);
  };
}
const debouncedRecompute = debounce(recompute, 400);

// ── File loading ───────────────────────────────────────────────────────────
async function loadFile(file) {
  if (!file) return;
  showOverlay('Decoding + analysing…');
  dropZone.classList.add('hidden');

  let bytes;
  try {
    const ab = await file.arrayBuffer();
    bytes = new Uint8Array(ab);
  } catch (e) {
    hideOverlay();
    showError('Could not read file: ' + e.message);
    return;
  }

  const t0 = performance.now();
  let result;
  try {
    result = await loadAudioBytesFull(
      bytes,
      state.fftSize,
      state.hopSize,
      state.melBands,
      state.windowFn,
      state.melFreqMin,
      state.melFreqMax,
    );
  } catch (e) {
    hideOverlay();
    showError('Decode/analysis error: ' + e.message);
    return;
  }
  state.timing.load = performance.now() - t0;
  state.timing.analysis = null; // combined in load timing initially

  state.audioBuffer = result[0];
  state.fftCache    = result[1];

  hideOverlay();
  updateViewportBounds();
  render();
}

// ── Viewport helpers ───────────────────────────────────────────────────────
function updateViewportBounds() {
  const cache = state.fftCache;
  if (!cache) return;

  const dur = cache.durationSecs();
  const nyq = cache.nyquistHz();

  // Reset to full range
  state.timeStart = NaN;
  state.timeEnd   = NaN;
  state.freqStart = NaN;
  state.freqEnd   = NaN;

  const tsEl = document.getElementById('time-start');
  const teEl = document.getElementById('time-end');
  const fsEl = document.getElementById('freq-start');
  const feEl = document.getElementById('freq-end');

  tsEl.max = dur; tsEl.step = dur / 1000; tsEl.value = 0;
  teEl.max = dur; teEl.step = dur / 1000; teEl.value = dur;
  fsEl.max = nyq; fsEl.step = Math.max(1, nyq / 1000); fsEl.value = 0;
  feEl.max = nyq; feEl.step = Math.max(1, nyq / 1000); feEl.value = nyq;

  document.getElementById('time-end-val').textContent  = dur.toFixed(2);
  document.getElementById('time-start-val').textContent = '0.00';
  document.getElementById('freq-start-val').textContent = '0';
  document.getElementById('freq-end-val').textContent   = Math.round(nyq);
}

function resetViewport() {
  state.timeStart = NaN;
  state.timeEnd   = NaN;
  state.freqStart = NaN;
  state.freqEnd   = NaN;
  if (state.fftCache) updateViewportBounds();
  render();
}

// ── Perf panel ─────────────────────────────────────────────────────────────
function ms(v) {
  if (v == null) return '—';
  const s = v.toFixed(1) + ' ms';
  return s;
}

function perfClass(v, fastThresh, slowThresh) {
  if (v == null) return '';
  if (v < fastThresh) return 'fast';
  if (v > slowThresh) return 'slow';
  return '';
}

function updatePerfPanel() {
  const { timing, fftCache, audioBuffer } = state;

  const pLoad = document.getElementById('p-load');
  pLoad.textContent = ms(timing.load);
  pLoad.className = 'pval ' + perfClass(timing.load, 200, 2000);

  const pAna = document.getElementById('p-analysis');
  pAna.textContent = timing.analysis != null ? ms(timing.analysis) : (timing.load != null ? '(in load)' : '—');
  if (timing.analysis != null) pAna.className = 'pval ' + perfClass(timing.analysis, 100, 1000);

  const pRen = document.getElementById('p-render');
  pRen.textContent = ms(timing.render);
  pRen.className = 'pval ' + perfClass(timing.render, 8, 33);

  if (fftCache) {
    document.getElementById('p-frames').textContent   = fftCache.frameCount();
    document.getElementById('p-duration').textContent = fftCache.durationSecs().toFixed(3) + ' s';
    document.getElementById('p-sr').textContent       = fftCache.sampleRate() + ' Hz';
    document.getElementById('p-nyquist').textContent  = Math.round(fftCache.nyquistHz()) + ' Hz';
  }

  if (audioBuffer) {
    document.getElementById('p-samples').textContent = audioBuffer.sampleCount().toLocaleString();
  }

  const tsv = isNaN(state.timeStart) ? 0 : state.timeStart;
  const tev = isNaN(state.timeEnd)   ? (state.fftCache ? state.fftCache.durationSecs() : 0) : state.timeEnd;
  const fsv = isNaN(state.freqStart) ? 0 : state.freqStart;
  const fev = isNaN(state.freqEnd)   ? (state.fftCache ? state.fftCache.nyquistHz() : 0) : state.freqEnd;

  document.getElementById('p-vp-time').textContent =
    tsv.toFixed(2) + '–' + tev.toFixed(2) + 's';
  document.getElementById('p-vp-freq').textContent =
    Math.round(fsv) + '–' + Math.round(fev) + 'Hz';
}

// ── Control visibility ─────────────────────────────────────────────────────
function syncControlVisibility() {
  const m = state.mode;
  document.getElementById('row-waveform-style').classList.toggle(
    'hidden', m === 'spectrogram');
  document.getElementById('row-waveform-fraction').classList.toggle(
    'hidden', m !== 'combined');
  document.getElementById('norm-logdb-params').classList.toggle(
    'hidden', state.normStrategy !== 'log_db');
}

// ── Canvas mouse: wheel=zoom, drag=pan ────────────────────────────────────
function canvasTimeRange() {
  if (!state.fftCache) return [0, 1];
  const dur = state.fftCache.durationSecs();
  const ts = isNaN(state.timeStart) ? 0   : state.timeStart;
  const te = isNaN(state.timeEnd)   ? dur : state.timeEnd;
  return [ts, te];
}

function clampTimeRange(ts, te) {
  if (!state.fftCache) return [ts, te];
  const dur = state.fftCache.durationSecs();
  const span = te - ts;
  ts = Math.max(0, Math.min(ts, dur - span));
  te = ts + span;
  if (te > dur) { te = dur; ts = Math.max(0, te - span); }
  return [ts, te];
}

canvas.addEventListener('wheel', (e) => {
  e.preventDefault();
  if (!state.fftCache) return;

  const [ts, te] = canvasTimeRange();
  const span = te - ts;
  const ratio = e.clientX / canvas.getBoundingClientRect().width;
  const pivot = ts + ratio * span;

  const factor = e.deltaY > 0 ? 1.15 : 0.87;
  let newTs = pivot - (pivot - ts) * factor;
  let newTe = pivot + (te - pivot) * factor;

  [newTs, newTe] = clampTimeRange(newTs, newTe);
  state.timeStart = newTs;
  state.timeEnd   = newTe;

  syncViewportSliders();
  render();
}, { passive: false });

canvas.addEventListener('mousedown', (e) => {
  if (!state.fftCache) return;
  const [ts, te] = canvasTimeRange();
  state._dragStartX   = e.clientX;
  state._dragTimeStart = ts;
  state._dragTimeEnd   = te;
});

canvas.addEventListener('mousemove', (e) => {
  if (state._dragStartX == null || !state.fftCache) return;
  const dur   = state.fftCache.durationSecs();
  const rect  = canvas.getBoundingClientRect();
  const span  = state._dragTimeEnd - state._dragTimeStart;
  const dx    = (e.clientX - state._dragStartX) / rect.width;
  const shift = -dx * span;

  let newTs = state._dragTimeStart + shift;
  let newTe = state._dragTimeEnd   + shift;
  [newTs, newTe] = clampTimeRange(newTs, newTe);
  state.timeStart = newTs;
  state.timeEnd   = newTe;

  syncViewportSliders();
  render();
});

function endDrag() { state._dragStartX = null; }
canvas.addEventListener('mouseup',    endDrag);
canvas.addEventListener('mouseleave', endDrag);

function syncViewportSliders() {
  if (!state.fftCache) return;
  const dur = state.fftCache.durationSecs();
  const ts = isNaN(state.timeStart) ? 0   : state.timeStart;
  const te = isNaN(state.timeEnd)   ? dur : state.timeEnd;

  document.getElementById('time-start').value = ts;
  document.getElementById('time-end').value   = te;
  document.getElementById('time-start-val').textContent = ts.toFixed(2);
  document.getElementById('time-end-val').textContent   = te.toFixed(2);
  document.getElementById('p-vp-time').textContent =
    ts.toFixed(2) + '–' + te.toFixed(2) + 's';
}

// ── Wire controls ──────────────────────────────────────────────────────────
function wireAnalysis(id, stateKey, parse = parseFloat) {
  document.getElementById(id).addEventListener('input', (e) => {
    state[stateKey] = parse(e.target.value);
    if (state.audioBuffer) debouncedRecompute();
  });
}

function wireRender(id, stateKey, parse = (v) => v) {
  document.getElementById(id).addEventListener('input', (e) => {
    state[stateKey] = parse(e.target.value);
    syncControlVisibility();
    render();
  });
}

function initControls() {
  // Analysis
  wireAnalysis('fft-size',    'fftSize',    parseInt);
  wireAnalysis('hop-size',    'hopSize',    parseInt);
  wireAnalysis('window-fn',   'windowFn',   (v) => v);
  wireAnalysis('mel-bands',   'melBands',   parseInt);
  wireAnalysis('mel-freq-min','melFreqMin', parseFloat);
  wireAnalysis('mel-freq-max','melFreqMax', parseFloat);

  // Render
  wireRender('mode',             'mode');
  wireRender('waveform-style',   'waveformStyle');
  wireRender('colormap',         'colormap');
  wireRender('norm-strategy',    'normStrategy');
  wireRender('norm-ref-mag',     'normRefMag',   parseFloat);
  wireRender('norm-floor-db',    'normFloorDb',  parseFloat);

  // Waveform fraction slider
  const wfFrac = document.getElementById('waveform-fraction');
  const wfVal  = document.getElementById('waveform-fraction-val');
  wfFrac.addEventListener('input', (e) => {
    state.waveformFraction = parseFloat(e.target.value);
    wfVal.textContent = state.waveformFraction.toFixed(2);
    render();
  });

  // Viewport sliders
  document.getElementById('time-start').addEventListener('input', (e) => {
    state.timeStart = parseFloat(e.target.value);
    document.getElementById('time-start-val').textContent = state.timeStart.toFixed(2);
    render();
  });
  document.getElementById('time-end').addEventListener('input', (e) => {
    state.timeEnd = parseFloat(e.target.value);
    document.getElementById('time-end-val').textContent = state.timeEnd.toFixed(2);
    render();
  });
  document.getElementById('freq-start').addEventListener('input', (e) => {
    state.freqStart = parseFloat(e.target.value);
    document.getElementById('freq-start-val').textContent = Math.round(state.freqStart);
    render();
  });
  document.getElementById('freq-end').addEventListener('input', (e) => {
    state.freqEnd = parseFloat(e.target.value);
    document.getElementById('freq-end-val').textContent = Math.round(state.freqEnd);
    render();
  });

  document.getElementById('btn-reset-viewport').addEventListener('click', resetViewport);

  // File controls
  const fileInput = document.getElementById('file-input');
  document.getElementById('btn-load-file').addEventListener('click',
    () => fileInput.click());
  fileInput.addEventListener('change', (e) => {
    if (e.target.files[0]) loadFile(e.target.files[0]);
    fileInput.value = '';
  });
}

// ── Drag and drop ──────────────────────────────────────────────────────────
function initDragDrop() {
  const wrap = document.getElementById('canvas-wrap');

  wrap.addEventListener('dragover', (e) => {
    e.preventDefault();
    dropZone.classList.add('drag-over');
  });
  wrap.addEventListener('dragleave', () => {
    dropZone.classList.remove('drag-over');
  });
  wrap.addEventListener('drop', (e) => {
    e.preventDefault();
    dropZone.classList.remove('drag-over');
    const file = e.dataTransfer.files[0];
    if (file) loadFile(file);
  });
}

// ── Init ───────────────────────────────────────────────────────────────────
async function main() {
  await init();

  const cvs = document.getElementById('viz-canvas');
  resizeCanvas();

  showOverlay('Initialising GPU…');
  try {
    state.renderer = await WasmRenderer.new(cvs);
  } catch (e) {
    hideOverlay();
    showError('GPU init failed: ' + e.message);
    return;
  }
  hideOverlay();

  initControls();
  initDragDrop();
  syncControlVisibility();

  new ResizeObserver(resizeCanvas).observe(cvs.parentElement);
}

main().catch((e) => showError('Fatal: ' + e.message));
