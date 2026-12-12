(function(){window.__OPENCODE_THEME_CONFIG__={"defaultTheme":"ember","themes":[{"id":"ember","name":"Ember","bg":"#12100e","panel":"#1a1712","element":"#262019","text":"#e8ddcb","muted":"#9a8b74","primary":"#ffb454","accent":"#ff7a59","success":"#8fd14f","warning":"#ffb454","error":"#ff5f56","info":"#62c7ef","border":"#3a3128"},{"id":"crimson-noir","name":"Crimson Noir","bg":"#110c0e","panel":"#1a1114","element":"#26181d","text":"#f0dfe3","muted":"#a3838c","primary":"#ff4d6d","accent":"#ff8fa3","success":"#70e000","warning":"#ffb703","error":"#ff2a55","info":"#72efdd","border":"#3b242c"},{"id":"midnight-jade","name":"Midnight Jade","bg":"#0b1210","panel":"#111b18","element":"#192823","text":"#ddeee7","muted":"#7fa397","primary":"#38d9a9","accent":"#63e6be","success":"#51cf66","warning":"#ffd43b","error":"#ff6b6b","info":"#4dabf7","border":"#243b34"},{"id":"nordic-frost","name":"Nordic Frost","bg":"#0f141c","panel":"#151c27","element":"#1e2838","text":"#e2ebf5","muted":"#889bb3","primary":"#66d9ef","accent":"#81a1c1","success":"#a3be8c","warning":"#ebcb8b","error":"#bf616a","info":"#88c0d0","border":"#2b384d"},{"id":"sakura-dusk","name":"Sakura Dusk","bg":"#141019","panel":"#1d1724","element":"#292033","text":"#efe4f7","muted":"#a391b5","primary":"#f78fb3","accent":"#c792ea","success":"#8ce99a","warning":"#ffe066","error":"#ff6b81","info":"#74c0fc","border":"#3c2e4a"}]};
/* Runtime theme engine for the OpenCode desktop app.
 * Injected by the Rust daemon over CDP (Page.addScriptToEvaluateOnNewDocument
 * + immediate Runtime.evaluate). Idempotent and hot-reload safe: re-evaluating
 * refreshes presets and styles without duplicating DOM nodes.
 * No :has(), no live backdrop-filter blur — uses OpenCode's native v1/v2 CSS
 * variables so the host app repaints at full speed.
 */
(function () {
  'use strict';

  var STORAGE_KEY = 'opencodeThemeConfig';
  var STYLE_ID = 'opencode-theme-style';
  var isVi = (navigator.language || '').toLowerCase().indexOf('vi') === 0;

  function normalizeConfig(raw) {
    if (raw && Array.isArray(raw.themes) && raw.themes.length > 0) {
      return {
        defaultTheme: raw.defaultTheme || raw.themes[0].id,
        themes: raw.themes
      };
    }
    var defs = (raw && raw.defs) || {};
    var theme = (raw && raw.theme) || {};
    return {
      defaultTheme: (raw && raw.name) || 'ember',
      themes: [{
        id: (raw && raw.name) || 'ember',
        name: (raw && raw.displayName) || 'Ember',
        bg: defs.bg || theme.background || '#12100e',
        panel: defs.panel || '#1a1712',
        element: defs.element || '#262019',
        text: defs.text || theme.text || '#e8ddcb',
        muted: defs.muted || '#9a8b74',
        primary: defs.primary || theme.primary || '#ffb454',
        accent: defs.accent || '#ff7a59',
        border: defs.border || '#3a3128'
      }]
    };
  }

  function hexToRgba(hex, alpha) {
    var h = String(hex || '#ffb454').replace('#', '');
    if (h.length === 3) h = h[0] + h[0] + h[1] + h[1] + h[2] + h[2];
    var n = parseInt(h.slice(0, 6), 16);
    if (isNaN(n)) return 'rgba(255,180,84,' + alpha + ')';
    return 'rgba(' + ((n >> 16) & 255) + ',' + ((n >> 8) & 255) + ',' + (n & 255) + ',' + alpha + ')';
  }

  function onBodyReady(fn) {
    if (document.body) {
      fn();
    } else {
      document.addEventListener('DOMContentLoaded', fn, { once: true });
    }
  }

  var cfg = normalizeConfig(window.__OPENCODE_THEME_CONFIG__);

  function findPreset(id) {
    for (var i = 0; i < cfg.themes.length; i++) {
      if (cfg.themes[i].id === id) return cfg.themes[i];
    }
    return cfg.themes[0];
  }

  function loadState() {
    var stored = {};
    try { stored = JSON.parse(localStorage.getItem(STORAGE_KEY) || '{}') || {}; } catch (e) { stored = {}; }
    var preset = findPreset(stored.preset || cfg.defaultTheme);
    return {
      preset: preset.id,
      primary: stored.primary || preset.primary,
      background: stored.background || preset.bg,
      panel: stored.panel || preset.panel || preset.bg,
      element: stored.element || preset.element || preset.panel || preset.bg,
      text: stored.text || preset.text,
      muted: stored.muted || preset.muted || '#9a8b74',
      accent: stored.accent || preset.accent || preset.primary,
      border: stored.border || preset.border || '#3a3128'
    };
  }

  function ensureStyle() {
    var el = document.getElementById(STYLE_ID);
    if (!el) {
      el = document.createElement('style');
      el.id = STYLE_ID;
      (document.head || document.documentElement).appendChild(el);
    }
    return el;
  }

  var state = loadState();

  function applyTheme() {
    var style = ensureStyle();
    var glow = hexToRgba(state.primary, 0.14);
    var focusRing = hexToRgba(state.primary, 0.45);
    style.textContent = [
      ':root{',
      '  --v2-background-bg-base:' + state.background + ' !important;',
      '  --v2-background-bg-deep:' + state.background + ' !important;',
      '  --v2-background-bg-layer-01:' + state.panel + ' !important;',
      '  --v2-background-bg-layer-02:' + state.element + ' !important;',
      '  --v2-background-bg-accent:' + state.primary + ' !important;',
      '  --v2-text-text-base:' + state.text + ' !important;',
      '  --v2-text-text-muted:' + state.muted + ' !important;',
      '  --v2-text-text-accent:' + state.primary + ' !important;',
      '  --v2-border-border-base:' + state.border + ' !important;',
      '  --v2-border-border-focus:' + state.primary + ' !important;',
      '  --background-base:' + state.background + ' !important;',
      '  --background-weak:' + state.panel + ' !important;',
      '  --surface-base:' + state.panel + ' !important;',
      '  --surface-raised-base:' + state.element + ' !important;',
      '  --text-base:' + state.text + ' !important;',
      '  --text-weak:' + state.muted + ' !important;',
      '  --border-base:' + state.border + ' !important;',
      '  --border-selected:' + state.primary + ' !important;',
      '}',
      'html,body{background:' + state.background + ' !important;color:' + state.text + ';}',
      '*:focus-visible{outline-color:' + focusRing + ';}',
      '#opencode-theme-boot{position:fixed;inset:0;z-index:2147483000;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:16px;transition:opacity .5s ease;background:radial-gradient(60% 50% at 50% 40%,' + glow + ',transparent 70%),' + state.background + ';color:' + state.text + ';font-family:ui-monospace,SFMono-Regular,Menlo,Consolas,monospace;}',
      '#opencode-theme-boot.gone{opacity:0;pointer-events:none;}',
      '.otb-title{font-size:clamp(18px,4.5vmin,30px);letter-spacing:.35em;font-weight:700;}',
      '.otb-sub{font-size:clamp(11px,2vmin,14px);opacity:.75;max-width:min(90vw,32rem);text-align:center;padding:0 16px;overflow-wrap:break-word;}',
      '.otb-track{width:min(70vw,420px);height:6px;border-radius:3px;background:rgba(255,255,255,.12);overflow:hidden;}',
      '.otb-fill{height:100%;width:35%;border-radius:3px;background:' + state.primary + ';animation:otb-slide 1.1s ease-in-out infinite;}',
      '@keyframes otb-slide{0%{transform:translateX(-110%);}100%{transform:translateX(310%);}}',
      '#opencode-theme-btn{position:fixed;left:12px;bottom:12px;z-index:2147483001;border:1px solid ' + state.border + ';background:' + state.panel + ';color:' + state.text + ';border-radius:999px;padding:6px 12px;font-size:12px;cursor:pointer;font-family:inherit;}',
      '#opencode-theme-btn:hover{border-color:' + state.primary + ';}',
      '#opencode-theme-modal{position:fixed;inset:0;z-index:2147483002;display:none;align-items:center;justify-content:center;background:rgba(0,0,0,.6);}',
      '#opencode-theme-modal.open{display:flex;}',
      '.otm-card{background:' + state.panel + ';color:' + state.text + ';border:1px solid ' + state.border + ';border-radius:12px;padding:20px 22px;width:min(92vw,380px);font-family:ui-monospace,Menlo,Consolas,monospace;font-size:13px;}',
      '.otm-presets{display:flex;flex-wrap:wrap;gap:6px;margin:10px 0 14px;}',
      '.otm-chip{display:inline-flex;align-items:center;gap:6px;padding:4px 10px;border-radius:999px;border:1px solid ' + state.border + ';background:' + state.background + ';color:' + state.text + ';font-size:11px;cursor:pointer;font-family:inherit;}',
      '.otm-chip.active{border-color:' + state.primary + ';color:' + state.primary + ';}',
      '.otm-dot{width:8px;height:8px;border-radius:50%;display:inline-block;}',
      '.otm-row{display:flex;align-items:center;justify-content:space-between;gap:12px;margin:8px 0;}',
      '.otm-row input[type=color]{width:44px;height:28px;border:1px solid ' + state.border + ';border-radius:4px;background:none;cursor:pointer;}',
      '.otm-actions{display:flex;gap:8px;margin-top:14px;}',
      '.otm-save{flex:1;padding:8px 0;border:none;border-radius:8px;background:' + state.primary + ';color:#12100e;font-weight:700;cursor:pointer;font-family:inherit;}',
      '.otm-reset{padding:8px 12px;border:1px solid ' + state.border + ';border-radius:8px;background:transparent;color:' + state.text + ';cursor:pointer;font-family:inherit;}'
    ].join('\n');
  }

  // Hot-reload hook: if already injected, refresh config & styles and return.
  if (typeof window.__opencodeThemeReload === 'function') {
    window.__opencodeThemeReload(cfg);
    return;
  }

  window.__opencodeThemeInjected = true;
  applyTheme();

  function syncModalInputs(modal) {
    if (!modal) return;
    modal.querySelectorAll('input[data-k]').forEach(function (input) {
      var k = input.getAttribute('data-k');
      if (state[k]) input.value = state[k];
    });
    modal.querySelectorAll('.otm-chip').forEach(function (chip) {
      chip.classList.toggle('active', chip.getAttribute('data-preset') === state.preset);
    });
  }

  function renderPresetChips(modal) {
    var box = modal && modal.querySelector('#otm-presets');
    if (!box) return;
    box.innerHTML = '';
    cfg.themes.forEach(function (preset) {
      var chip = document.createElement('button');
      chip.type = 'button';
      chip.className = 'otm-chip' + (preset.id === state.preset ? ' active' : '');
      chip.setAttribute('data-preset', preset.id);
      chip.innerHTML = '<span class="otm-dot" style="background:' + preset.primary + '"></span>' + preset.name;
      chip.addEventListener('click', function () {
        state = {
          preset: preset.id,
          primary: preset.primary,
          background: preset.bg,
          panel: preset.panel || preset.bg,
          element: preset.element || preset.panel || preset.bg,
          text: preset.text,
          muted: preset.muted || '#9a8b74',
          accent: preset.accent || preset.primary,
          border: preset.border || '#3a3128'
        };
        applyTheme();
        syncModalInputs(modal);
      });
      box.appendChild(chip);
    });
  }

  window.__opencodeThemeReload = function (nextCfg) {
    cfg = normalizeConfig(nextCfg);
    state = loadState();
    applyTheme();
    var modal = document.getElementById('opencode-theme-modal');
    if (modal) {
      renderPresetChips(modal);
      syncModalInputs(modal);
    }
  };

  onBodyReady(function () {
    // Boot HUD: visible briefly until app shell finishes loading, then fades away.
    if (!document.getElementById('opencode-theme-boot')) {
      var boot = document.createElement('div');
      boot.id = 'opencode-theme-boot';
      boot.setAttribute('role', 'status');
      boot.innerHTML =
        '<div class="otb-title">OPENCODE</div>' +
        '<div class="otb-track"><div class="otb-fill"></div></div>' +
        '<div class="otb-sub" id="opencode-theme-boot-sub">' + (isVi ? 'đang tải…' : 'loading…') + '</div>';
      document.body.appendChild(boot);
      var started = Date.now();
      var sub = boot.querySelector('#opencode-theme-boot-sub');
      var timer = setInterval(function () {
        if (sub) sub.textContent = (isVi ? 'đang tải… ' : 'loading… ') + Math.floor((Date.now() - started) / 1000) + 's';
      }, 250);
      var dismissed = false;
      var dismiss = function () {
        if (dismissed) return;
        dismissed = true;
        clearInterval(timer);
        boot.classList.add('gone');
        setTimeout(function () { if (boot.parentNode) boot.remove(); }, 600);
      };
      boot.addEventListener('click', dismiss, { once: true });
      var onReady = function () { setTimeout(dismiss, 500); };
      if (document.readyState === 'complete') onReady();
      else window.addEventListener('load', onReady, { once: true });
      setTimeout(dismiss, 10000);
    }

    // Settings button + theme customizer modal.
    if (!document.getElementById('opencode-theme-btn')) {
      var btn = document.createElement('button');
      btn.id = 'opencode-theme-btn';
      btn.type = 'button';
      btn.textContent = isVi ? 'Tùy chỉnh giao diện' : 'Custom theme';
      document.body.appendChild(btn);

      var modal = document.createElement('div');
      modal.id = 'opencode-theme-modal';
      modal.innerHTML =
        '<div class="otm-card">' +
        '<div style="font-weight:700;font-size:15px;margin-bottom:4px;">' + (isVi ? 'Tùy chỉnh giao diện' : 'Custom theme') + '</div>' +
        '<div class="otm-presets" id="otm-presets"></div>' +
        '<div class="otm-row"><span>' + (isVi ? 'Màu chính' : 'Primary') + '</span><input type="color" data-k="primary"></div>' +
        '<div class="otm-row"><span>' + (isVi ? 'Nền chính' : 'Background') + '</span><input type="color" data-k="background"></div>' +
        '<div class="otm-row"><span>' + (isVi ? 'Nền panel' : 'Panel') + '</span><input type="color" data-k="panel"></div>' +
        '<div class="otm-row"><span>' + (isVi ? 'Màu chữ' : 'Text') + '</span><input type="color" data-k="text"></div>' +
        '<div class="otm-row"><span>' + (isVi ? 'Điểm nhấn' : 'Accent') + '</span><input type="color" data-k="accent"></div>' +
        '<div class="otm-actions">' +
        '<button type="button" class="otm-reset" id="opencode-theme-reset">' + (isVi ? 'Đặt lại' : 'Reset') + '</button>' +
        '<button type="button" class="otm-save" id="opencode-theme-save">' + (isVi ? 'Lưu' : 'Save') + '</button>' +
        '</div>' +
        '</div>';
      document.body.appendChild(modal);

      renderPresetChips(modal);
      syncModalInputs(modal);

      btn.addEventListener('click', function () {
        syncModalInputs(modal);
        modal.classList.add('open');
      });
      modal.addEventListener('click', function (e) {
        if (e.target === modal) modal.classList.remove('open');
      });
      document.addEventListener('keydown', function (e) {
        if (e.key === 'Escape' && modal.classList.contains('open')) {
          modal.classList.remove('open');
        }
      });
      modal.querySelectorAll('input[data-k]').forEach(function (input) {
        input.addEventListener('input', function () {
          state[input.getAttribute('data-k')] = input.value;
          applyTheme();
        });
      });
      modal.querySelector('#opencode-theme-reset').addEventListener('click', function () {
        var preset = findPreset(state.preset);
        state = {
          preset: preset.id,
          primary: preset.primary,
          background: preset.bg,
          panel: preset.panel || preset.bg,
          element: preset.element || preset.panel || preset.bg,
          text: preset.text,
          muted: preset.muted || '#9a8b74',
          accent: preset.accent || preset.primary,
          border: preset.border || '#3a3128'
        };
        try { localStorage.removeItem(STORAGE_KEY); } catch (e) {}
        applyTheme();
        syncModalInputs(modal);
      });
      modal.querySelector('#opencode-theme-save').addEventListener('click', function () {
        try { localStorage.setItem(STORAGE_KEY, JSON.stringify(state)); } catch (e) {}
        applyTheme();
        modal.classList.remove('open');
      });
    }
  });
})();

})();