// Enhancement only: the page and its controls remain usable if a CDN is unavailable.
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

if (!reducedMotion.matches) {
  Promise.all([
    import('https://esm.sh/framer-motion@12.23.26?bundle'),
    import('https://esm.sh/lenis@1.3.17?bundle'),
  ]).then(([motion, lenisModule]) => {
    const { animate, inView } = motion;
    const lenis = new lenisModule.default({ autoRaf: true, anchors: true, lerp: 0.09 });

    animate('.hero-head > *', { opacity: [0, 1], y: [24, 0] }, {
      duration: 0.8, delay: (index) => index * 0.09, ease: [0.22, 1, 0.36, 1],
    });
    animate('.hero-line', { y: [35, 0], opacity: [0, 1] }, {
      duration: 0.9, delay: (index) => 0.2 + index * 0.12, ease: [0.22, 1, 0.36, 1],
    });
    animate('.app-showcase-wrap', { opacity: [0, 1], y: [55, 0] }, {
      duration: 1, delay: 0.35, ease: [0.22, 1, 0.36, 1],
    });

    document.querySelectorAll('.story-row, .section-header, .dl-card, .bento-card, .security-row, .install-card, .about-card').forEach((element) => {
      inView(element, () => {
        animate(element, { opacity: [0, 1], y: [32, 0] }, {
          duration: 0.7, ease: [0.22, 1, 0.36, 1],
        });
      }, { amount: 0.15 });
    });

    reducedMotion.addEventListener('change', (event) => {
      if (event.matches) lenis.destroy();
    });
  }).catch(() => {
    // Native scrolling and the unanimated page are the fallback.
  });
}
