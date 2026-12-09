// One-click, per-OS downloads for the landing page.
//
// The page ships with working direct links to the current release's
// installers, so downloading works even if this script never runs. This
// script then (1) highlights the visitor's operating system and points the
// hero button at its installer, and (2) asks GitHub for the newest release
// and swaps in its assets, so future releases need no page edit. If the
// GitHub API is unreachable or rate-limited, the static links stay as they
// are; nothing on the page depends on the request succeeding.

const REPO = "AhmedIrfan7/file_mind";
const RELEASES_PAGE = `https://github.com/${REPO}/releases/latest`;

// Which release asset each download link should get. `.sig` files are
// updater signatures, never something a person should download.
const ASSET_PATTERNS = {
  "windows-exe": /-setup\.exe$/i,
  "windows-msi": /\.msi$/i,
  "mac-dmg": /\.dmg$/i,
  "linux-appimage": /\.AppImage$/i,
  "linux-deb": /\.deb$/i,
  "linux-rpm": /\.rpm$/i,
};

const OS_LABELS = { windows: "Windows", mac: "macOS", linux: "Linux" };
const OS_PRIMARY_ASSET = { windows: "windows-exe", mac: "mac-dmg", linux: "linux-appimage" };

function detectOs() {
  const platform = (navigator.userAgentData?.platform ?? navigator.platform ?? "").toLowerCase();
  const ua = navigator.userAgent.toLowerCase();
  // Phones and tablets cannot run a desktop installer: no recommendation.
  if (/android|iphone|ipad|ipod|mobile/.test(ua)) return null;
  if (platform.includes("win") || ua.includes("windows")) return "windows";
  if (platform.includes("mac") || ua.includes("mac os")) return "mac";
  if (platform.includes("linux") || ua.includes("linux") || ua.includes("x11")) return "linux";
  return null;
}

function formatSize(bytes) {
  if (!bytes) return "";
  const mb = bytes / (1024 * 1024);
  return mb >= 10 ? `${Math.round(mb)} MB` : `${mb.toFixed(1)} MB`;
}

function highlight(os) {
  const card = document.querySelector(`.os-card[data-os="${os}"]`);
  if (!card) return;
  card.classList.add("os-card-recommended");
  const badge = card.querySelector(".os-badge");
  if (badge) badge.hidden = false;
  // Show the visitor's own platform first.
  card.parentElement.prepend(card);

  // The hero button becomes a direct download for this OS. Tagging it with
  // the same data-asset key means the newest-release update below refreshes
  // it along with the card's own button.
  const hero = document.getElementById("hero-download");
  const primary = document.querySelector(`.os-card [data-asset="${OS_PRIMARY_ASSET[os]}"]`);
  if (hero && primary) {
    hero.dataset.asset = OS_PRIMARY_ASSET[os];
    hero.href = primary.href;
    const label = document.getElementById("hero-download-label");
    if (label) label.textContent = `Download for ${OS_LABELS[os]}`;
    // Swap the generic download arrow for this platform's icon.
    const heroIcon = document.getElementById("hero-download-icon");
    const osIcon = card.querySelector(".os-icon svg");
    if (heroIcon && osIcon) heroIcon.replaceChildren(osIcon.cloneNode(true));
  }
}

function applyRelease(release) {
  const assets = release.assets.filter((a) => !a.name.endsWith(".sig"));
  for (const [key, pattern] of Object.entries(ASSET_PATTERNS)) {
    const asset = assets.find((a) => pattern.test(a.name));
    for (const link of document.querySelectorAll(`[data-asset="${key}"]`)) {
      link.href = asset ? asset.browser_download_url : RELEASES_PAGE;
      link.title = asset ? asset.name : "See all files on the releases page";
    }
    for (const size of document.querySelectorAll(`[data-size="${key}"]`)) {
      size.textContent = asset ? formatSize(asset.size) : "";
    }
  }
  const version = release.tag_name;
  for (const el of document.querySelectorAll("[data-version]")) {
    el.textContent = version;
  }
}

async function loadLatestRelease() {
  try {
    const response = await fetch(`https://api.github.com/repos/${REPO}/releases/latest`, {
      headers: { Accept: "application/vnd.github+json" },
    });
    if (!response.ok) return;
    applyRelease(await response.json());
  } catch {
    // Offline or blocked: the static links already work.
  }
}

const os = detectOs();
if (os) highlight(os);
void loadLatestRelease();
