import React, { useEffect, useState } from "react";
import { api, isTauriRuntime, resolveAssetUrl } from "../lib/tauri";

const faviconMemoryCache = new Map<string, string>();

interface BrandIconProps {
  idOrUrl: string;
  className?: string;
}

function extractDomain(raw: string): string | null {
  try {
    const normalized = raw.startsWith("http://") || raw.startsWith("https://")
      ? raw
      : raw.includes(".")
        ? `https://${raw}`
        : null;
    if (!normalized) return null;
    const u = new URL(normalized);
    return u.hostname;
  } catch {
    return null;
  }
}

/**
 * Crisp custom SVG brand logos for built-in services, PLUS automatic high-res
 * website Favicon fetching with clean fallback for any custom bookmark!
 */
export const BrandIcon: React.FC<BrandIconProps> = ({ idOrUrl, className = "w-10 h-10" }) => {
  const key = idOrUrl.toLowerCase();
  const domain = extractDomain(idOrUrl);
  const [cachedSrc, setCachedSrc] = useState<string | null>(() =>
    domain ? (faviconMemoryCache.get(domain) ?? null) : null,
  );
  const [faviconStep, setFaviconStep] = useState<0 | 1 | 2>(0);

  useEffect(() => {
    if (!domain || !isTauriRuntime()) return;
    if (faviconMemoryCache.has(domain)) {
      setCachedSrc(faviconMemoryCache.get(domain) ?? null);
      return;
    }
    let alive = true;
    void api
      .getCachedFavicon(`https://${domain}`)
      .then((localPath) => {
        if (!alive || !localPath) return;
        const resolved = resolveAssetUrl(localPath);
        if (resolved) {
          faviconMemoryCache.set(domain, resolved);
          setCachedSrc(resolved);
        }
      })
      .catch(() => {});
    return () => {
      alive = false;
    };
  }, [domain]);

  if (key === "browser" || key === "prime-browser") {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <defs>
          <linearGradient id="pbGrad" x1="8" y1="8" x2="56" y2="56" gradientUnits="userSpaceOnUse">
            <stop stopColor="#ffffff" />
            <stop offset="1" stopColor="#7dd3fc" />
          </linearGradient>
        </defs>
        <circle cx="32" cy="32" r="22" stroke="url(#pbGrad)" strokeWidth="3.5" />
        <ellipse cx="32" cy="32" rx="10.5" ry="22" stroke="url(#pbGrad)" strokeWidth="2.6" opacity="0.85" />
        <path d="M11 25.5H53M11 38.5H53" stroke="url(#pbGrad)" strokeWidth="2.4" opacity="0.8" />
        <path d="M38.5 22L30 30L25.5 42L34 34L38.5 22Z" fill="#38bdf8" stroke="#ffffff" strokeWidth="1.6" strokeLinejoin="round" />
      </svg>
    );
  }

  if (key === "transmission" || key === "primetorrent" || key === "torrents") {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <defs>
          <linearGradient id="ptGrad" x1="12" y1="8" x2="52" y2="56" gradientUnits="userSpaceOnUse">
            <stop stopColor="#ffffff" />
            <stop offset="1" stopColor="#fda4af" />
          </linearGradient>
        </defs>
        <path
          d="M32 10V37M32 37L21 26M32 37L43 26"
          stroke="url(#ptGrad)"
          strokeWidth="4.6"
          strokeLinecap="round"
          strokeLinejoin="round"
        />
        <path
          d="M14 40C14 46.6 20.4 52 32 52C43.6 52 50 46.6 50 40"
          stroke="#ffffff"
          strokeWidth="4.2"
          strokeLinecap="round"
        />
        <circle cx="17" cy="20" r="3.2" fill="#38bdf8" />
        <circle cx="47" cy="20" r="3.2" fill="#38bdf8" />
      </svg>
    );
  }

  if (key.includes("youtube") || key === "yt-tv" || key === "yt") {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <rect x="6" y="15" width="52" height="34" rx="11" fill="#ffffff" />
        <path d="M27 24.5L41 32L27 39.5V24.5Z" fill="#e11d48" />
      </svg>
    );
  }

  if (key.includes("twitch")) {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <path
          d="M15 10L10 18.5V47.5H21.5V55L29 47.5H37.5L52 33V10H15ZM47 30.5L39.5 38H28.5L22.5 44V38H15.5V15H47V30.5Z"
          fill="#ffffff"
        />
        <rect x="36.5" y="21" width="4.5" height="12.5" rx="1.2" fill="#ffffff" />
        <rect x="26" y="21" width="4.5" height="12.5" rx="1.2" fill="#ffffff" />
      </svg>
    );
  }

  if (key.includes("netflix")) {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <path d="M18 11H26.5V53H18V11Z" fill="#ffffff" opacity="0.72" />
        <path d="M37.5 11H46V53H37.5V11Z" fill="#ffffff" opacity="0.72" />
        <path d="M18 11H26.8L46 53H37.2L18 11Z" fill="#ffffff" />
      </svg>
    );
  }

  if (key.includes("spotify")) {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <circle cx="32" cy="32" r="24" fill="#ffffff" />
        <path d="M20.5 25.5C28 23.2 38.5 23.8 45 27.5" stroke="#15803d" strokeWidth="4.2" strokeLinecap="round" />
        <path d="M22.2 33.4C28.5 31.6 37.1 32.1 42.6 35.2" stroke="#15803d" strokeWidth="3.6" strokeLinecap="round" />
        <path d="M24 40.8C29 39.4 35.8 39.8 40.3 42.3" stroke="#15803d" strokeWidth="3.1" strokeLinecap="round" />
      </svg>
    );
  }

  if (key.includes("steam")) {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <circle cx="32" cy="32" r="23" stroke="#ffffff" strokeWidth="3.6" />
        <circle cx="39.5" cy="24.5" r="7" stroke="#ffffff" strokeWidth="3.6" />
        <circle cx="39.5" cy="24.5" r="3" fill="#ffffff" />
        <circle cx="24" cy="40.5" r="5.5" stroke="#ffffff" strokeWidth="3.4" />
        <path d="M27.8 36.2L34 29.5" stroke="#ffffff" strokeWidth="5.2" strokeLinecap="round" />
        <path d="M10.5 34.5L21 39.2" stroke="#ffffff" strokeWidth="5.5" strokeLinecap="round" />
      </svg>
    );
  }

  if (key.includes("google.com") || key === "google") {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <circle cx="32" cy="32" r="24" fill="#ffffff" />
        <path d="M46.4 32.4C46.4 31.2 46.3 30.1 46.1 29H32V35.4H40.1C39.7 37.4 38.5 39.1 36.8 40.2V44.4H42C45 41.6 46.4 37.5 46.4 32.4Z" fill="#4285F4" />
        <path d="M32 47C36.1 47 39.5 45.6 42 44.4L36.8 40.2C35.4 41.1 33.8 41.7 32 41.7C28.1 41.7 24.8 39.1 23.6 35.6H18.3V39.9C20.8 44.8 26 47 32 47Z" fill="#34A853" />
        <path d="M23.6 35.6C23.3 34.7 23.1 33.4 23.1 32C23.1 30.6 23.3 29.3 23.6 28.4V24.1H18.3C17.2 26.5 16.5 29.2 16.5 32C16.5 34.8 17.2 37.5 18.3 39.9L23.6 35.6Z" fill="#FBBC05" />
        <path d="M32 22.3C34.2 22.3 36.2 23.1 37.7 24.5L42.1 20.1C39.5 17.7 36.1 16.5 32 16.5C26 16.5 20.8 19.2 18.3 24.1L23.6 28.4C24.8 24.9 28.1 22.3 32 22.3Z" fill="#EA4335" />
      </svg>
    );
  }

  if (key.includes("pcgamingwiki") || key.includes("proton")) {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <path d="M32 9L51 17V31.5C51 43.2 42.9 51.8 32 55.5C21.1 51.8 13 43.2 13 31.5V17L32 9Z" stroke="#ffffff" strokeWidth="3.6" strokeLinejoin="round" />
        <path d="M23 33H30M26.5 29.5V36.5" stroke="#ffffff" strokeWidth="3" strokeLinecap="round" />
        <circle cx="39" cy="31" r="2.2" fill="#38bdf8" />
        <circle cx="43" cy="35" r="2.2" fill="#ffffff" />
      </svg>
    );
  }

  if (key.includes("github.com") || key === "github") {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <path
          fillRule="evenodd"
          clipRule="evenodd"
          d="M32 10C19.8 10 10 19.9 10 32.2C10 42 16.3 50.3 25 53.2C26.1 53.4 26.5 52.7 26.5 52.1C26.5 51.6 26.5 49.8 26.5 47.8C20.4 49.1 19.1 45.2 19.1 45.2C18.1 42.6 16.7 42 16.7 42C14.7 40.6 16.9 40.6 16.9 40.6C19.1 40.8 20.3 42.9 20.3 42.9C22.2 46.3 25.4 45.3 26.6 44.7C26.8 43.3 27.4 42.3 28 41.8C23.1 41.2 18 39.3 18 30.9C18 28.5 18.8 26.5 20.3 25C20.1 24.4 19.3 22.1 20.5 19.1C20.5 19.1 22.4 18.5 26.5 21.3C28.3 20.8 30.2 20.6 32 20.6C33.8 20.6 35.7 20.8 37.5 21.3C41.6 18.5 43.5 19.1 43.5 19.1C44.7 22.1 43.9 24.4 43.7 25C45.2 26.5 46 28.5 46 30.9C46 39.3 40.9 41.2 36 41.8C36.8 42.5 37.5 43.8 37.5 45.9C37.5 48.9 37.5 51.3 37.5 52.1C37.5 52.7 37.9 53.4 39 53.2C47.7 50.3 54 42 54 32.2C54 19.9 44.2 10 32 10Z"
          fill="#ffffff"
        />
      </svg>
    );
  }

  if (key.includes("paypal")) {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className}>
        <path d="M24.2 13H39.8C47.4 13 51.5 17.2 50 24.6C48.4 32.4 42.7 36.2 34.8 36.2H29.4L26.7 50H17.8L24.2 13Z" fill="#ffffff" />
        <path d="M29.5 21.5H42.2C47.8 21.5 51.2 24.8 50 30.8C48.7 37.2 43.9 40.5 37.3 40.5H32.5L30.2 52.5H22.8L29.5 21.5Z" fill="#38bdf8" opacity="0.88" />
      </svg>
    );
  }

  if (key.includes("revolut")) {
    return (
      <svg viewBox="0 0 64 64" fill="none" className={className} aria-label="Revolut">
        <rect x="14" y="22.5" width="10.2" height="31.5" rx="1" fill="currentColor" />
        <path
          d="M14 10H36C45.8 10 51.5 15.1 51.5 22.8C51.5 29.3 47.3 33.9 40.3 35.1L52 54H40.1L28.4 35.6H27.2V27.4H35.6C39.4 27.4 41.6 25.6 41.6 22.7C41.6 19.7 39.4 18 35.6 18H14V10Z"
          fill="currentColor"
        />
      </svg>
    );
  }

  // Real high-res website Favicon for custom bookmarks — served from permanent local disk cache!
  if (domain && (cachedSrc || faviconStep < 2)) {
    const src =
      cachedSrc ||
      (faviconStep === 0
        ? `https://www.google.com/s2/favicons?domain=${encodeURIComponent(domain)}&sz=128`
        : `https://${domain}/favicon.ico`);
    return (
      <img
        src={src}
        alt={domain}
        onError={() => {
          if (cachedSrc) {
            setCachedSrc(null);
          } else {
            setFaviconStep((s) => (s + 1) as 0 | 1 | 2);
          }
        }}
        className={`${className} rounded-xl object-contain bg-white/10 p-1`}
        draggable={false}
      />
    );
  }

  // Clean fallback globe if offline
  return (
    <svg viewBox="0 0 64 64" fill="none" className={className}>
      <circle cx="32" cy="32" r="21" stroke="#ffffff" strokeWidth="3.5" />
      <ellipse cx="32" cy="32" rx="10" ry="21" stroke="#ffffff" strokeWidth="2.6" />
      <path d="M12 25H52M12 39H52" stroke="#ffffff" strokeWidth="2.6" />
    </svg>
  );
};
