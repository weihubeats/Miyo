(function () {
  var statusEl = document.getElementById('status');
  var btnEl = document.getElementById('btn-ping');
  var internals = window.__TAURI_INTERNALS__;
  var frames = 0;
  var ipcCount = 0;
  var lastErr = '-';

  function invoke(cmd, args) {
    if (!internals || !internals.invoke) return Promise.reject(new Error('no __TAURI_INTERNALS__'));
    return internals.invoke(cmd, args);
  }

  function render() {
    if (!statusEl) return;
    statusEl.textContent = [
      'URL: ' + location.href,
      'UA: ' + navigator.userAgent,
      'Viewport: ' + window.innerWidth + 'x' + window.innerHeight + ' dpr=' + window.devicePixelRatio,
      'rAF frames: ' + frames,
      'Heartbeat IPC sent: ' + ipcCount,
      'Last IPC error: ' + lastErr,
    ].join('\n');
  }

  invoke('plugin:miyo|report_startup_stage', { stage: 'diag-plain-html-loaded' }).catch(function () {});
  invoke('plugin:event|emit', { event: 'miyo:frontend-ready', payload: null }).catch(function (e) {
    lastErr = String(e);
  });

  var lastBeat = 0;
  function tick(now) {
    frames += 1;
    if (now - lastBeat >= 1000) {
      lastBeat = now;
      ipcCount += 1;
      invoke('plugin:miyo|render_heartbeat').catch(function (e) {
        lastErr = String(e);
      });
    }
    if (frames % 15 === 0 || frames < 5) render();
    requestAnimationFrame(tick);
  }
  requestAnimationFrame(tick);

  if (btnEl) {
    btnEl.addEventListener('click', function () {
      invoke('plugin:miyo|log_frontend_error', { message: '[diag-plain] manual ping clicked' })
        .then(function () {
          lastErr = 'ok (ping logged)';
          render();
        })
        .catch(function (e) {
          lastErr = String(e);
          render();
        });
    });
  }
})();
