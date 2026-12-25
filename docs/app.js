(function () {
  'use strict';

  var REPO = 'kuberbassi/semester';
  var RELEASES_FALLBACK = 'https://github.com/' + REPO + '/releases/latest';

  // ── Footer Year ────────────────────────────────────────────────────────────
  var yearEl = document.getElementById('footer-year');
  if (yearEl) {
    var year = new Date().getFullYear();
    yearEl.textContent = year <= 2025 ? '2025' : '2025-' + String(year).slice(-2);
  }

  // ── Theme Toggle (Obsidian Dark / Porcelain Light) ─────────────────────────
  var themeToggle = document.getElementById('theme-toggle');
  var mobileThemeToggle = document.getElementById('mobile-theme-toggle');
  var mobileThemeLabel = document.getElementById('mobile-theme-label');
  var sunIcon = document.getElementById('theme-icon-sun');
  var moonIcon = document.getElementById('theme-icon-moon');

  function syncThemeIcons() {
    var current = document.documentElement.getAttribute('data-theme') || 'dark';
    if (sunIcon && moonIcon) {
      sunIcon.style.display = current === 'dark' ? 'block' : 'none';
      moonIcon.style.display = current === 'light' ? 'block' : 'none';
    }
    if (mobileThemeToggle && mobileThemeLabel) {
      var label = current === 'dark' ? 'Light mode' : 'Dark mode';
      mobileThemeLabel.textContent = label;
      mobileThemeToggle.setAttribute('aria-label', 'Switch to ' + label.toLowerCase());
      var icon = mobileThemeToggle.querySelector('i');
      if (icon) icon.className = current === 'dark' ? 'ph ph-sun' : 'ph ph-moon';
    }
  }
  syncThemeIcons();

  function toggleTheme() {
      var next = document.documentElement.getAttribute('data-theme') === 'light' ? 'dark' : 'light';
      document.documentElement.setAttribute('data-theme', next);
      try {
        localStorage.setItem('semester_site_theme', next);
      } catch (_) { /* ignore */ }
      syncThemeIcons();
  }
  if (themeToggle) themeToggle.addEventListener('click', toggleTheme);
  if (mobileThemeToggle) mobileThemeToggle.addEventListener('click', toggleTheme);

  // ── Mobile Navigation Drawer ───────────────────────────────────────────────
  var mobileMenuBtn = document.getElementById('mobile-menu-btn');
  var mobileNav = document.getElementById('mobile-nav');

  function setMobileMenu(open) {
    if (!mobileMenuBtn || !mobileNav) return;
    mobileNav.classList.toggle('open', open);
    mobileNav.inert = !open;
    mobileNav.setAttribute('aria-hidden', open ? 'false' : 'true');
    mobileMenuBtn.setAttribute('aria-expanded', open ? 'true' : 'false');
    mobileMenuBtn.setAttribute('aria-label', open ? 'Close navigation menu' : 'Open navigation menu');
  }

  if (mobileMenuBtn && mobileNav) {
    mobileMenuBtn.addEventListener('click', function () {
      setMobileMenu(!mobileNav.classList.contains('open'));
    });
    var mobileLinks = mobileNav.querySelectorAll('a');
    for (var m = 0; m < mobileLinks.length; m++) {
      mobileLinks[m].addEventListener('click', function () {
        setMobileMenu(false);
      });
    }
    window.addEventListener('resize', function () {
      if (window.innerWidth > 900) setMobileMenu(false);
    });
    document.addEventListener('keydown', function (event) {
      if (event.key === 'Escape' && mobileNav.classList.contains('open')) {
        setMobileMenu(false);
        mobileMenuBtn.focus();
      }
    });
    document.addEventListener('click', function (event) {
      if (mobileNav.classList.contains('open') && !mobileNav.contains(event.target) && !mobileMenuBtn.contains(event.target)) setMobileMenu(false);
    });
  }

  // ── OS Detection for Primary Hero CTA ──────────────────────────────────────
  function detectPlatform() {
    var ua = (navigator.userAgent || '').toLowerCase();
    if (ua.indexOf('android') !== -1) return 'android';
    if (ua.indexOf('win') !== -1) return 'windows';
    return 'other';
  }

  var platform = detectPlatform();
  var releaseState = {
    tag: 'Loading release',
    releaseUrl: RELEASES_FALLBACK,
    windowsUrl: RELEASES_FALLBACK,
    androidUrl: RELEASES_FALLBACK,
    windowsName: 'Checking GitHub Releases…',
    windowsSize: 'Installer assets are loaded directly from GitHub.',
    androidName: 'Checking GitHub Releases…',
    androidSize: 'APK assets are loaded directly from GitHub.',
    publishedAt: 'Checking GitHub Releases…',
    notes: 'Loading the latest release information from GitHub…',
    hasRelease: false,
    hasWindowsInstaller: false,
    hasAndroidApk: false,
  };

  function applyReleaseUI() {
    var winDownload = document.getElementById('win-download-btn');
    var androidDownload = document.getElementById('android-download-btn');
    var primaryDownload = document.getElementById('primary-download-btn');
    var winAssetsLink = document.getElementById('win-assets-link');
    if (winDownload) winDownload.setAttribute('href', releaseState.windowsUrl || RELEASES_FALLBACK);
    if (androidDownload) androidDownload.setAttribute('href', releaseState.androidUrl || RELEASES_FALLBACK);
    if (winAssetsLink) winAssetsLink.setAttribute('href', releaseState.releaseUrl || RELEASES_FALLBACK);
    if (primaryDownload) {
      primaryDownload.setAttribute(
        'href',
        platform === 'android' ? (releaseState.androidUrl || RELEASES_FALLBACK) : (releaseState.windowsUrl || RELEASES_FALLBACK),
      );
    }

    var navVersion = document.getElementById('nav-version');
    var heroReleaseText = document.getElementById('hero-release-text');
    var releaseTag = document.getElementById('release-tag');
    var releaseDate = document.getElementById('release-date');
    var winFile = document.getElementById('win-filename');
    var winSize = document.getElementById('win-size');
    var guideWinFile = document.getElementById('guide-win-file');
    var hashCommand = document.getElementById('hash-cmd');
    var androidFile = document.getElementById('android-filename');
    var androidSize = document.getElementById('android-size');
    var primaryLabel = document.getElementById('primary-download-label');
    var primaryPlatformIcon = document.getElementById('primary-platform-icon');
    var winDownloadLabel = document.getElementById('win-download-label');
    var androidDownloadLabel = document.getElementById('android-download-label');
    var primaryMeta = document.getElementById('primary-download-meta');
    var cardWin = document.getElementById('card-windows');
    var cardAndroid = document.getElementById('card-android');

    if (navVersion) navVersion.textContent = releaseState.tag;
    if (releaseTag) releaseTag.textContent = releaseState.tag;
    if (releaseDate) releaseDate.textContent = releaseState.publishedAt;
    if (heroReleaseText) heroReleaseText.textContent = releaseState.hasRelease
      ? releaseState.tag + ' · Windows x64 & Android installers'
      : 'Windows x64 & Android installers';
    if (winFile) winFile.textContent = releaseState.windowsName;
    if (winSize) winSize.textContent = releaseState.windowsSize;
    if (winAssetsLink) winAssetsLink.textContent = 'View all assets on GitHub Releases';
    if (guideWinFile) guideWinFile.textContent = releaseState.windowsName;
    if (hashCommand) hashCommand.textContent = 'Get-FileHash "$env:USERPROFILE\\Downloads\\YOUR-INSTALLER.exe" -Algorithm SHA256';
    if (androidFile) androidFile.textContent = releaseState.androidName;
    if (androidSize) androidSize.textContent = releaseState.androidSize;
    if (winDownloadLabel) winDownloadLabel.textContent = releaseState.hasWindowsInstaller ? 'Download for Windows' : 'View Windows releases';
    if (androidDownloadLabel) androidDownloadLabel.textContent = releaseState.hasAndroidApk ? 'Download for Android' : 'View Android releases';

    if (platform === 'android') {
      if (primaryPlatformIcon) primaryPlatformIcon.setAttribute('href', '#icon-android');
      if (cardWin) cardWin.classList.remove('recommended');
      if (cardAndroid) cardAndroid.classList.add('recommended');
      if (primaryLabel) primaryLabel.textContent = releaseState.hasAndroidApk ? 'Download for Android (APK)' : 'View Android releases';
      if (primaryMeta) primaryMeta.textContent = releaseState.hasAndroidApk
        ? 'Android 8.0+ · Opens GitHub Release ' + releaseState.tag
        : 'Android 8.0+ · Opens the official GitHub Releases page';
    } else {
      if (primaryLabel) primaryLabel.textContent = releaseState.hasWindowsInstaller ? 'Download for Windows (x64)' : 'View Windows releases';
      if (primaryMeta) primaryMeta.textContent = releaseState.hasWindowsInstaller
        ? 'Windows 10 / 11 (x64) · Direct installer from GitHub Release ' + releaseState.tag
        : 'Windows 10 / 11 (x64) · Opens the official GitHub Releases page';
    }
  }

  applyReleaseUI();

  function trustedReleaseAssetUrl(asset) {
    if (!asset || typeof asset.browser_download_url !== 'string') return '';
    try {
      var url = new URL(asset.browser_download_url);
      return url.origin === 'https://github.com' && url.pathname.indexOf('/' + REPO + '/releases/download/') === 0
        ? url.href
        : '';
    } catch (_) {
      return '';
    }
  }

  function formatAssetSize(bytes) {
    if (!Number.isFinite(bytes) || bytes <= 0) return 'Size shown on GitHub Releases';
    var mb = bytes / (1024 * 1024);
    return (mb >= 100 ? mb.toFixed(0) : mb.toFixed(1)) + ' MB · Direct from GitHub Releases';
  }

  function loadLatestRelease() {
    var controller = new AbortController();
    var timeout = window.setTimeout(function () { controller.abort(); }, 7000);
    fetch('https://api.github.com/repos/' + REPO + '/releases/latest', {
      headers: { Accept: 'application/vnd.github+json' },
      cache: 'default',
      signal: controller.signal,
    }).then(function (response) {
      if (response.status === 404) {
        var missingRelease = new Error('No published release');
        missingRelease.code = 'NO_RELEASE';
        throw missingRelease;
      }
      if (!response.ok) throw new Error('GitHub Releases returned HTTP ' + response.status);
      return response.json();
    }).then(function (release) {
      var assets = Array.isArray(release.assets) ? release.assets : [];
      var windowsAsset =
        assets.find(function (asset) {
          return /-windows-x64-setup\.exe$/i.test(asset.name || '') && trustedReleaseAssetUrl(asset);
        }) ||
        assets.find(function (asset) {
          return /[_-]x64-setup\.exe$/i.test(asset.name || '') && trustedReleaseAssetUrl(asset);
        });
      var androidAsset =
        assets.find(function (asset) {
          return /-android-universal\.apk$/i.test(asset.name || '') && trustedReleaseAssetUrl(asset);
        }) ||
        assets.find(function (asset) {
          return /^Semester-android\.apk$/i.test(asset.name || '') && trustedReleaseAssetUrl(asset);
        });
      var releaseUrl = typeof release.html_url === 'string' && release.html_url.indexOf('https://github.com/' + REPO + '/releases/') === 0
        ? release.html_url
        : RELEASES_FALLBACK;

      releaseState.tag = release.tag_name || release.name || 'Latest';
      releaseState.releaseUrl = releaseUrl;
      releaseState.windowsUrl = windowsAsset ? trustedReleaseAssetUrl(windowsAsset) : releaseUrl;
      // Mobile browsers can stall at 100% on GitHub's direct APK redirect, so open the latest release page.
      releaseState.androidUrl = releaseUrl;
      releaseState.windowsName = windowsAsset ? windowsAsset.name : 'Windows installer not published in this release';
      releaseState.windowsSize = windowsAsset ? formatAssetSize(windowsAsset.size) : 'See available assets on GitHub Releases';
      releaseState.androidName = androidAsset ? androidAsset.name : 'Android APK not published in this release';
      releaseState.androidSize = androidAsset ? formatAssetSize(androidAsset.size) : 'See available assets on GitHub Releases';
      releaseState.publishedAt = release.published_at
        ? new Date(release.published_at).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' })
        : 'See GitHub Releases';
      releaseState.notes = typeof release.body === 'string' && release.body.trim()
        ? release.body.trim()
        : 'No release notes were published for this version.';
      releaseState.hasRelease = true;
      releaseState.hasWindowsInstaller = Boolean(windowsAsset);
      releaseState.hasAndroidApk = Boolean(androidAsset);
      applyReleaseUI();
    }).catch(function (error) {
      if (error && error.code === 'NO_RELEASE') {
        releaseState.tag = 'No release yet';
        releaseState.publishedAt = 'Not published yet';
        releaseState.windowsName = 'No Windows installer published yet';
        releaseState.androidName = 'No Android APK published yet';
        releaseState.windowsSize = 'The first signed release is not available yet.';
        releaseState.androidSize = 'The first signed release is not available yet.';
        releaseState.notes = 'No public Semester release is available yet. The installer buttons will open the official GitHub Releases page until the first release is published.';
        releaseState.hasRelease = false;
        releaseState.hasWindowsInstaller = false;
        releaseState.hasAndroidApk = false;
      } else {
        releaseState.tag = 'GitHub Releases';
        releaseState.publishedAt = 'Unable to load release metadata';
        releaseState.windowsName = 'Browse Windows installers on GitHub';
        releaseState.androidName = 'Browse Android APKs on GitHub';
        releaseState.windowsSize = 'The official release page is still available.';
        releaseState.androidSize = 'The official release page is still available.';
        releaseState.notes = 'The landing page could not load release details from GitHub. Open the official releases page to view available installers and notes.';
        releaseState.hasRelease = false;
        releaseState.hasWindowsInstaller = false;
        releaseState.hasAndroidApk = false;
      }
      releaseState.releaseUrl = RELEASES_FALLBACK;
      releaseState.windowsUrl = RELEASES_FALLBACK;
      releaseState.androidUrl = RELEASES_FALLBACK;
      applyReleaseUI();
    }).finally(function () {
      window.clearTimeout(timeout);
    });
  }

  loadLatestRelease();

  var modal = document.getElementById('notes-modal');
  var modalTitle = document.getElementById('notes-modal-title');
  var modalBody = document.getElementById('notes-modal-body');
  var openNotesBtn = document.getElementById('open-notes-btn');
  var closeNotesBtn = document.getElementById('close-notes-btn');

  function closeModal() {
    if (modal) modal.classList.remove('open');
  }

  if (openNotesBtn && modal) {
    openNotesBtn.addEventListener('click', function () {
      if (modalTitle) modalTitle.textContent = 'Semester ' + releaseState.tag + ' | Release Notes';
      if (modalBody) modalBody.textContent = releaseState.notes;
      modal.classList.add('open');
    });
  }
  if (closeNotesBtn) closeNotesBtn.addEventListener('click', closeModal);
  if (modal) {
    modal.addEventListener('click', function (e) {
      if (e.target === modal) closeModal();
    });
  }
  document.addEventListener('keydown', function (e) {
    if (e.key === 'Escape') {
      closeModal();
      setMobileMenu(false);
    }
  });

  // ── Copy SHA-256 Verification Command ──────────────────────────────────────
  var copyBtn = document.getElementById('copy-hash-btn');
  var hashCmdEl = document.getElementById('hash-cmd');
  if (copyBtn && hashCmdEl) {
    copyBtn.addEventListener('click', function () {
      var text = hashCmdEl.textContent || '';
      if (!navigator.clipboard) return;
      navigator.clipboard.writeText(text).then(function () {
        copyBtn.textContent = 'Copied';
        setTimeout(function () {
          copyBtn.textContent = 'Copy';
        }, 1600);
      }).catch(function () { /* ignore */ });
    });
  }

  // ── Interactive Native Window Preview (Tabs + Live Bunk-Guard Simulator) ───
  var tabBtns = document.querySelectorAll('[data-preview-tab]');
  for (var t = 0; t < tabBtns.length; t++) {
    tabBtns[t].addEventListener('click', function (ev) {
      var btn = ev.currentTarget;
      var target = btn.getAttribute('data-preview-tab');
      for (var j = 0; j < tabBtns.length; j++) {
        var isMatch = tabBtns[j] === btn;
        tabBtns[j].classList.toggle('active', isMatch);
        tabBtns[j].setAttribute('aria-selected', isMatch ? 'true' : 'false');
      }
      var panes = document.querySelectorAll('.preview-view');
      for (var k = 0; k < panes.length; k++) {
        panes[k].classList.toggle('active', panes[k].id === 'preview-' + target);
      }
    });
  }

  var TARGET_PCT = 75;
  var DIAL_CIRC = 2 * Math.PI * 42;
  var demoSubjects = [
    { code: 'CIC-209', name: 'Data Structures', attended: 29, total: 36 },
    { code: 'ES-201', name: 'Computational Methods', attended: 24, total: 34 },
    { code: 'ECC-207', name: 'Digital Logic & Design', attended: 23, total: 28 },
    { code: 'CIC-205', name: 'Discrete Mathematics', attended: 21, total: 26 },
  ];

  var listEl = document.getElementById('preview-subject-list');
  var dialArc = document.getElementById('preview-dial-arc');
  var overallPctEl = document.getElementById('preview-overall-pct');
  var overallCountEl = document.getElementById('preview-overall-count');
  var bunkPillEl = document.getElementById('preview-bunk-pill');
  var riskPillEl = document.getElementById('preview-risk-pill');

  function renderPreviewDashboard() {
    var totalAtt = 0;
    var totalCls = 0;
    var riskCount = 0;

    for (var i = 0; i < demoSubjects.length; i++) {
      var s = demoSubjects[i];
      totalAtt += s.attended;
      totalCls += s.total;
      if ((s.attended / Math.max(1, s.total)) * 100 < TARGET_PCT) {
        riskCount++;
      }
    }

    var pct = totalCls > 0 ? (totalAtt / totalCls) * 100 : 0;
    var rounded = Math.round(pct);
    var safeBunks = Math.max(0, Math.floor((totalAtt * 100 - TARGET_PCT * totalCls) / TARGET_PCT));
    var needed = pct < TARGET_PCT ? Math.ceil((TARGET_PCT * totalCls - totalAtt * 100) / (100 - TARGET_PCT)) : 0;

    if (dialArc) {
      dialArc.style.strokeDashoffset = String(DIAL_CIRC * (1 - Math.min(100, pct) / 100));
    }
    if (overallPctEl) overallPctEl.textContent = rounded + '%';
    if (overallCountEl) {
      overallCountEl.textContent = totalAtt + ' / ' + totalCls + ' eligible classes · Goal ' + TARGET_PCT + '%';
    }
    if (bunkPillEl) {
      if (pct >= TARGET_PCT) {
        bunkPillEl.textContent = safeBunks + (safeBunks === 1 ? ' Safe Bunk' : ' Safe Bunks');
        bunkPillEl.className = 'stat-pill good tabular';
      } else {
        bunkPillEl.textContent = 'Need ' + needed + ' cls';
        bunkPillEl.className = 'stat-pill risk tabular';
      }
    }
    if (riskPillEl) {
      riskPillEl.textContent = riskCount === 0
        ? 'All Subjects On Track'
        : riskCount + ' Below Target';
      riskPillEl.className = riskCount === 0 ? 'stat-pill good tabular' : 'stat-pill risk tabular';
    }

    if (!listEl) return;
    listEl.textContent = '';

    for (var idx = 0; idx < demoSubjects.length; idx++) {
      (function (index) {
        var sub = demoSubjects[index];
        var subPct = Math.round((sub.attended / Math.max(1, sub.total)) * 100);
        var below = subPct < TARGET_PCT;

        var row = document.createElement('div');
        row.className = 'sub-row';

        var meta = document.createElement('div');
        meta.className = 'sub-meta';
        var code = document.createElement('div');
        code.className = 'sub-code';
        code.textContent = sub.code + ' · ' + sub.attended + '/' + sub.total;
        var name = document.createElement('div');
        name.className = 'sub-name';
        name.textContent = sub.name;
        meta.appendChild(code);
        meta.appendChild(name);

        var controls = document.createElement('div');
        controls.className = 'sub-controls';

        var pctSpan = document.createElement('span');
        pctSpan.className = 'sub-pct tabular';
        pctSpan.style.color = below ? 'var(--rose)' : 'var(--emerald)';
        pctSpan.textContent = subPct + '%';

        var plusBtn = document.createElement('button');
        plusBtn.type = 'button';
        plusBtn.className = 'mini-mark-btn present';
        plusBtn.title = 'Mark Present (+1)';
        plusBtn.setAttribute('aria-label', 'Mark ' + sub.name + ' present');
        plusBtn.textContent = '+';
        plusBtn.addEventListener('click', function () {
          demoSubjects[index].attended += 1;
          demoSubjects[index].total += 1;
          renderPreviewDashboard();
        });

        var minusBtn = document.createElement('button');
        minusBtn.type = 'button';
        minusBtn.className = 'mini-mark-btn absent';
        minusBtn.title = 'Mark Absent';
        minusBtn.setAttribute('aria-label', 'Mark ' + sub.name + ' absent');
        minusBtn.textContent = '−';
        minusBtn.addEventListener('click', function () {
          demoSubjects[index].total += 1;
          renderPreviewDashboard();
        });

        controls.appendChild(pctSpan);
        controls.appendChild(plusBtn);
        controls.appendChild(minusBtn);

        row.appendChild(meta);
        row.appendChild(controls);
        listEl.appendChild(row);
      })(idx);
    }
  }

  renderPreviewDashboard();
})();
