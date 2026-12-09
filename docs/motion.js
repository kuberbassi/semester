// The content is visible and usable even when these optional enhancements fail.
const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
let lenis;
let stopParallax;
let previewAnimation;

function startSmoothScroll() {
  if (reducedMotion.matches || lenis) return;
  import('https://esm.sh/lenis@1.3.17?bundle').then(({ default: Lenis }) => {
    if (reducedMotion.matches || lenis) return;
    lenis = new Lenis({ autoRaf: true, anchors: { offset: -85 }, lerp: 0.09 });
  }).catch(() => {});
}

function startMotion() {
  if (reducedMotion.matches) return;
  import('https://esm.sh/framer-motion@12.23.26?bundle').then(({ animate, inView, scroll }) => {
    if (reducedMotion.matches) return;
    const ease = [0.22, 1, 0.36, 1];
    document.querySelectorAll('.hero-kicker, .hero-line, .hero-sub, .hero-cta-row, .hero-meta-strip').forEach((element, index) => {
      animate(element, { opacity: [0, 1], y: [22, 0] }, { duration: 0.7, delay: index * 0.08, ease });
    });
    animate('.app-showcase-wrap', { opacity: [0, 1], y: [35, 0] }, { duration: 0.9, delay: 0.2, ease });
    if (window.matchMedia('(min-width: 1001px)').matches) {
      previewAnimation = animate('.hero-preview', { y: [0, -24] }, { ease: 'linear' });
      stopParallax = scroll(previewAnimation, { target: document.querySelector('.hero'), offset: ['start start', 'end start'] });
    }

    document.querySelectorAll('.story-intro, .story-row, .section-header, .dl-card, .bento-card, .security-row, .install-card, .about-card').forEach((element) => {
      inView(element, () => {
        if (!reducedMotion.matches) animate(element, { opacity: [0, 1], y: [28, 0] }, { duration: 0.75, ease });
      }, { amount: 0.2 });
    });
  }).catch(() => {});
}

startSmoothScroll();
startMotion();
reducedMotion.addEventListener('change', (event) => {
  if (event.matches && lenis) {
    lenis.destroy();
    lenis = undefined;
  } else if (!event.matches) {
    startSmoothScroll();
  }
  if (event.matches && stopParallax) {
    stopParallax();
    previewAnimation.stop();
    document.querySelector('.hero-preview').style.transform = '';
    stopParallax = undefined;
  }
});
