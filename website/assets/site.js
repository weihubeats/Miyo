(function () {
  var figures = Array.prototype.slice.call(document.querySelectorAll('[data-zoom]'));
  if (!figures.length) return;

  var items = figures.map(function (fig) {
    var img = fig.querySelector('img');
    var cap = fig.querySelector('figcaption');
    return { src: img.currentSrc || img.src, alt: img.alt || '', caption: cap ? cap.textContent.trim() : '' };
  });

  var box = document.createElement('div');
  box.className = 'lightbox';
  box.setAttribute('role', 'dialog');
  box.setAttribute('aria-modal', 'true');
  box.setAttribute('aria-label', 'Screenshot preview');
  box.innerHTML =
    '<button class="lightbox-close" type="button" aria-label="Close">✕</button>' +
    '<button class="lightbox-prev" type="button" aria-label="Previous">‹</button>' +
    '<button class="lightbox-next" type="button" aria-label="Next">›</button>' +
    '<div class="lightbox-inner"><img alt=""><div class="lightbox-caption"></div></div>';
  document.body.appendChild(box);

  var boxImg = box.querySelector('img');
  var boxCap = box.querySelector('.lightbox-caption');
  var current = 0;

  function show(index) {
    current = (index + items.length) % items.length;
    var item = items[current];
    boxImg.src = item.src;
    boxImg.alt = item.alt;
    boxCap.textContent = item.caption;
    box.querySelector('.lightbox-prev').style.display = items.length > 1 ? '' : 'none';
    box.querySelector('.lightbox-next').style.display = items.length > 1 ? '' : 'none';
  }

  function open(index) {
    show(index);
    box.classList.add('open');
    document.body.classList.add('lightbox-open');
  }

  function close() {
    box.classList.remove('open');
    document.body.classList.remove('lightbox-open');
  }

  figures.forEach(function (fig, index) {
    fig.addEventListener('click', function () { open(index); });
    var img = fig.querySelector('img');
    img.setAttribute('tabindex', '0');
    img.setAttribute('role', 'button');
    img.addEventListener('keydown', function (e) {
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); open(index); }
    });
    if (!fig.querySelector('.zoom-hint')) {
      var hint = document.createElement('span');
      hint.className = 'zoom-hint';
      hint.textContent = 'Click to zoom';
      fig.appendChild(hint);
    }
  });

  box.addEventListener('click', function (e) {
    if (e.target === box) close();
  });
  box.querySelector('.lightbox-close').addEventListener('click', close);
  box.querySelector('.lightbox-prev').addEventListener('click', function (e) { e.stopPropagation(); show(current - 1); });
  box.querySelector('.lightbox-next').addEventListener('click', function (e) { e.stopPropagation(); show(current + 1); });
  document.addEventListener('keydown', function (e) {
    if (!box.classList.contains('open')) return;
    if (e.key === 'Escape') close();
    if (e.key === 'ArrowLeft') show(current - 1);
    if (e.key === 'ArrowRight') show(current + 1);
  });
})();
