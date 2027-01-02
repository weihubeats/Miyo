(function () {
  'use strict';

  var THEME_KEY = 'miyo-theme';
  var root = document.documentElement;

  function getStoredTheme() {
    try {
      var value = localStorage.getItem(THEME_KEY);
      return value === 'light' || value === 'dark' ? value : 'system';
    } catch (err) {
      return 'system';
    }
  }

  function storeTheme(value) {
    try {
      if (value === 'system') localStorage.removeItem(THEME_KEY);
      else localStorage.setItem(THEME_KEY, value);
    } catch (err) {
      /* storage may be unavailable in private contexts */
    }
  }

  function applyTheme(value) {
    if (value === 'light' || value === 'dark') root.setAttribute('data-theme', value);
    else root.removeAttribute('data-theme');
    var buttons = document.querySelectorAll('[data-theme-toggle]');
    var isZh = (root.lang || '').toLowerCase().indexOf('zh') === 0;
    var labels = isZh
      ? { system: '跟随系统（点击切换主题）', light: '浅色主题（点击切换）', dark: '深色主题（点击切换）' }
      : { system: 'System theme (click to switch)', light: 'Light theme (click to switch)', dark: 'Dark theme (click to switch)' };
    Array.prototype.forEach.call(buttons, function (button) {
      button.setAttribute('title', labels[value]);
      button.setAttribute('aria-label', labels[value]);
      button.setAttribute('data-theme-choice', value);
    });
  }

  applyTheme(getStoredTheme());

  function setupThemeToggle() {
    var buttons = document.querySelectorAll('[data-theme-toggle]');
    Array.prototype.forEach.call(buttons, function (button) {
      button.addEventListener('click', function () {
        var order = ['system', 'light', 'dark'];
        var current = getStoredTheme();
        var next = order[(order.indexOf(current) + 1) % order.length];
        storeTheme(next);
        applyTheme(next);
      });
    });
  }

  function setupMobileNav() {
    var toggle = document.querySelector('[data-menu-toggle]');
    var panel = document.getElementById('mobile-nav');
    if (!toggle || !panel) return;

    function close() {
      panel.hidden = true;
      toggle.setAttribute('aria-expanded', 'false');
      document.body.classList.remove('nav-open');
    }

    function open() {
      panel.hidden = false;
      toggle.setAttribute('aria-expanded', 'true');
      document.body.classList.add('nav-open');
      var first = panel.querySelector('a, button');
      if (first) first.focus();
    }

    toggle.addEventListener('click', function () {
      if (panel.hidden) open();
      else close();
    });

    panel.addEventListener('click', function (event) {
      if (event.target && event.target.closest && event.target.closest('a')) close();
    });

    document.addEventListener('keydown', function (event) {
      if (event.key === 'Escape' && !panel.hidden) {
        close();
        toggle.focus();
      }
    });

    document.addEventListener('click', function (event) {
      if (panel.hidden) return;
      if (event.target === toggle || toggle.contains(event.target)) return;
      if (panel.contains(event.target)) return;
      close();
    });

    window.addEventListener('resize', function () {
      if (window.innerWidth > 900 && !panel.hidden) close();
    });
  }

  function setupLightbox() {
    var items = [];
    var seen = [];

    function addFigure(fig) {
      if (seen.indexOf(fig) !== -1) return;
      seen.push(fig);
      var img = fig.querySelector('img');
      if (!img) return;
      var cap = fig.querySelector('figcaption');
      items.push({ trigger: fig, src: img.currentSrc || img.src, alt: img.alt || '', caption: cap ? cap.textContent.trim() : img.alt || '' });
    }

    Array.prototype.forEach.call(document.querySelectorAll('[data-zoom]'), addFigure);
    Array.prototype.forEach.call(document.querySelectorAll('.doc-content img'), function (img) {
      if (img.closest('[data-zoom]') || img.hasAttribute('data-no-zoom')) return;
      seen.push(img);
      items.push({ trigger: img, src: img.currentSrc || img.src, alt: img.alt || '', caption: img.alt || '' });
    });
    if (!items.length) return;

    var box = document.createElement('div');
    box.className = 'lightbox';
    box.setAttribute('role', 'dialog');
    box.setAttribute('aria-modal', 'true');
    box.setAttribute('aria-hidden', 'true');
    box.setAttribute('aria-label', 'Screenshot preview');
    box.innerHTML =
      '<button class="lightbox-close" type="button" aria-label="Close">✕</button>' +
      '<button class="lightbox-prev" type="button" aria-label="Previous">‹</button>' +
      '<button class="lightbox-next" type="button" aria-label="Next">›</button>' +
      '<div class="lightbox-inner"><img alt=""><div class="lightbox-caption"></div></div>';
    document.body.appendChild(box);

    var boxImg = box.querySelector('img');
    var boxCap = box.querySelector('.lightbox-caption');
    var closeBtn = box.querySelector('.lightbox-close');
    var prevBtn = box.querySelector('.lightbox-prev');
    var nextBtn = box.querySelector('.lightbox-next');
    var current = 0;
    var lastTrigger = null;

    function show(index) {
      current = (index + items.length) % items.length;
      var item = items[current];
      boxImg.src = item.src;
      boxImg.alt = item.alt;
      boxCap.textContent = item.caption;
      prevBtn.style.display = items.length > 1 ? '' : 'none';
      nextBtn.style.display = items.length > 1 ? '' : 'none';
    }

    function open(index, trigger) {
      lastTrigger = trigger || null;
      show(index);
      box.classList.add('open');
      box.setAttribute('aria-hidden', 'false');
      document.body.classList.add('lightbox-open');
      closeBtn.focus();
    }

    function close() {
      box.classList.remove('open');
      box.setAttribute('aria-hidden', 'true');
      document.body.classList.remove('lightbox-open');
      if (lastTrigger && typeof lastTrigger.focus === 'function') lastTrigger.focus();
    }

    items.forEach(function (item, index) {
      var el = item.trigger;
      if (el.tagName === 'IMG') {
        el.setAttribute('tabindex', '0');
        el.setAttribute('role', 'button');
      }
      el.addEventListener('click', function () { open(index, el); });
      if (el.tagName === 'IMG') {
        el.addEventListener('keydown', function (event) {
          if (event.key === 'Enter' || event.key === ' ') {
            event.preventDefault();
            open(index, el);
          }
        });
      }
    });

    box.addEventListener('click', function (event) {
      if (event.target === box) close();
    });
    closeBtn.addEventListener('click', close);
    prevBtn.addEventListener('click', function (event) { event.stopPropagation(); show(current - 1); });
    nextBtn.addEventListener('click', function (event) { event.stopPropagation(); show(current + 1); });

    document.addEventListener('keydown', function (event) {
      if (!box.classList.contains('open')) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        close();
      } else if (event.key === 'ArrowLeft') {
        show(current - 1);
      } else if (event.key === 'ArrowRight') {
        show(current + 1);
      } else if (event.key === 'Tab') {
        var focusables = [closeBtn, prevBtn, nextBtn].filter(function (btn) { return btn.style.display !== 'none'; });
        if (!focusables.length) return;
        var idx = focusables.indexOf(document.activeElement);
        if (event.shiftKey && idx <= 0) {
          event.preventDefault();
          focusables[focusables.length - 1].focus();
        } else if (!event.shiftKey && idx === focusables.length - 1) {
          event.preventDefault();
          focusables[0].focus();
        }
      }
    });
  }

  function setupToc() {
    var links = Array.prototype.slice.call(document.querySelectorAll('.doc-toc a[href^="#"]'));
    if (!links.length || !('IntersectionObserver' in window)) return;
    var byId = new Map();
    links.forEach(function (link) {
      var id = decodeURIComponent(link.getAttribute('href').slice(1));
      var target = document.getElementById(id);
      if (target) byId.set(target, link);
    });
    if (!byId.size) return;
    var current = null;
    var observer = new IntersectionObserver(function (entries) {
      entries.forEach(function (entry) {
        if (!entry.isIntersecting) return;
        if (current) current.classList.remove('active');
        current = byId.get(entry.target) || null;
        if (current) current.classList.add('active');
      });
    }, { rootMargin: '-80px 0px -65% 0px', threshold: 0 });
    byId.forEach(function (_, target) { observer.observe(target); });
  }

  function setupPluginFilter() {
    var input = document.querySelector('[data-plugin-search]');
    var grid = document.querySelector('[data-plugin-grid]');
    if (!input || !grid) return;
    var cards = Array.prototype.slice.call(grid.querySelectorAll('[data-plugin-card]'));
    var buttons = Array.prototype.slice.call(document.querySelectorAll('[data-plugin-filter]'));
    var empty = document.querySelector('[data-plugin-empty]');
    var activeKind = 'all';

    function apply() {
      var query = input.value.trim().toLowerCase();
      var visible = 0;
      cards.forEach(function (card) {
        var kind = card.getAttribute('data-kind') || '';
        var haystack = (card.getAttribute('data-search') || '').toLowerCase();
        var match = (activeKind === 'all' || kind === activeKind) && (!query || haystack.indexOf(query) !== -1);
        card.hidden = !match;
        if (match) visible += 1;
      });
      if (empty) empty.hidden = visible > 0;
    }

    input.addEventListener('input', apply);
    buttons.forEach(function (button) {
      button.addEventListener('click', function () {
        activeKind = button.getAttribute('data-plugin-filter') || 'all';
        buttons.forEach(function (other) {
          var selected = other === button;
          other.classList.toggle('is-active', selected);
          other.setAttribute('aria-pressed', selected ? 'true' : 'false');
        });
        apply();
      });
    });
    apply();
  }

  function setupDocDetails() {
    var isMobile = window.innerWidth <= 900;
    Array.prototype.forEach.call(document.querySelectorAll('.doc-nav-wrap, .doc-toc-wrap'), function (details) {
      details.open = !isMobile;
    });
  }

  function setupDocSearch() {
    var input = document.querySelector('[data-doc-search]');
    var results = document.querySelector('[data-doc-results]');
    if (!input || !results) return;
    var indexUrl = input.getAttribute('data-search-index');
    var cache = null;
    var pending = null;

    function load() {
      if (cache) return Promise.resolve(cache);
      if (!pending) {
        pending = fetch(indexUrl)
          .then(function (res) { return res.json(); })
          .then(function (data) { cache = data; return data; })
          .catch(function () { return []; });
      }
      return pending;
    }

    function hide() {
      results.hidden = true;
      results.innerHTML = '';
    }

    function search(query) {
      var q = query.trim().toLowerCase();
      if (!q) {
        hide();
        return;
      }
      load().then(function (items) {
        var matches = items.filter(function (item) {
          var haystack = [
            item.title,
            item.description,
            item.category,
            (item.tags || []).join(' '),
            (item.headings || []).join(' '),
          ]
            .join(' ')
            .toLowerCase();
          return haystack.indexOf(q) !== -1;
        });
        results.innerHTML = '';
        if (!matches.length) {
          var empty = document.createElement('div');
          empty.className = 'doc-search-result';
          empty.textContent = document.documentElement.lang.toLowerCase().indexOf('zh') === 0 ? '没有匹配的文档' : 'No matching documents';
          results.appendChild(empty);
          results.hidden = false;
          return;
        }
        matches.slice(0, 12).forEach(function (item) {
          var link = document.createElement('a');
          link.className = 'doc-search-result';
          link.href = item.url;
          var title = document.createElement('strong');
          title.textContent = item.title;
          var meta = document.createElement('span');
          meta.textContent = item.category + ' · ' + (item.language === 'zh' ? '中文' : 'EN');
          var desc = document.createElement('p');
          desc.textContent = item.description;
          link.appendChild(title);
          link.appendChild(meta);
          link.appendChild(desc);
          results.appendChild(link);
        });
        results.hidden = false;
      });
    }

    input.addEventListener('input', function () { search(input.value); });
    input.addEventListener('focus', function () { if (input.value.trim()) search(input.value); });
    document.addEventListener('click', function (event) {
      if (event.target === input || results.contains(event.target)) return;
      hide();
    });
    input.addEventListener('keydown', function (event) {
      if (event.key === 'Escape') {
        hide();
        input.blur();
      }
    });
  }

  function init() {
    setupThemeToggle();
    setupMobileNav();
    setupLightbox();
    setupToc();
    setupPluginFilter();
    setupDocDetails();
    setupDocSearch();
  }

  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', init);
  else init();
})();
