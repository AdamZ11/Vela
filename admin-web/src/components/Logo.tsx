// A Vela admin logója (design/arculat/02-ikonok/web-admin/vela-admin-logo.svg) és a négy sávos jel.

/** `live`: szkennelés közben a négy sáv kivezérlésjelzőként mozog. */
export function Logo({ width = 150, live = false }: { width?: number; live?: boolean }) {
  return (
    <svg width={width} height={Math.round((width * 64) / 292)} viewBox="0 0 292 64" role="img" aria-label="Vela admin" className={live ? 'live' : undefined}>
      <path d="M8.75 10 L29.75 54 L29.75 18 Z" fill="#F4F4F5" stroke="#F4F4F5" strokeWidth="2" strokeLinejoin="round" />
      <rect x="35.75" y="17.2" width="4" height="32.6" rx="2" fill="#F0C46A" />
      <rect x="41.25" y="15.1" width="4" height="23.2" rx="2" fill="#F5906B" />
      <rect x="46.75" y="13.1" width="4" height="13.7" rx="2" fill="#EC6F9B" />
      <rect x="52.25" y="11" width="4" height="4.3" rx="2" fill="#A78BFA" />
      <g transform="translate(76 14.4) scale(0.82)">
        <g fill="none" stroke="#F4F4F5" strokeWidth="5.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M3 12 L14 40 L25 12" />
          <path d="M35.5 26 H62.5 A13.5 13.5 0 1 0 58.5 35.5" />
          <path d="M74.5 3 V40" />
          <path d="M86.5 26 A13.5 13.5 0 1 0 113.5 26 A13.5 13.5 0 1 0 86.5 26" />
          <path d="M113.5 12.5 V40" />
        </g>
      </g>
      <path d="M186 20 V48" stroke="#3F3F46" strokeWidth="1.5" strokeLinecap="round" />
      <g transform="translate(198 25.2) scale(0.55)">
        <g fill="none" stroke="#A1A1AA" strokeWidth="5.5" strokeLinecap="round" strokeLinejoin="round">
          <path d="M3 26 A13.5 13.5 0 1 0 30 26 A13.5 13.5 0 1 0 3 26" />
          <path d="M30 12.5 V40" />
          <path d="M38.5 26 A13.5 13.5 0 1 0 65.5 26 A13.5 13.5 0 1 0 38.5 26" />
          <path d="M65.5 3 V40" />
          <path d="M76 12.5 V40" />
          <path d="M76 22 A9 9 0 0 1 94 22 V40" />
          <path d="M94 22 A9 9 0 0 1 112 22 V40" />
          <path d="M123 12.5 V40" />
          <path d="M134 12.5 V40" />
          <path d="M134 24 A11 11 0 0 1 156 24 V40" />
        </g>
        <circle cx="123" cy="3.2" r="3.2" fill="#A1A1AA" />
      </g>
    </svg>
  );
}

/** Csak a jel (a vitorla és a négy sáv), a szűk menühöz. */
export function Mark({ size = 36, live = false }: { size?: number; live?: boolean }) {
  return (
    <svg width={size} height={size} viewBox="6 6 54 52" role="img" aria-label="Vela admin" className={live ? 'live' : undefined}>
      <path d="M8.75 10 L29.75 54 L29.75 18 Z" fill="#F4F4F5" stroke="#F4F4F5" strokeWidth="2" strokeLinejoin="round" />
      <rect x="35.75" y="17.2" width="4" height="32.6" rx="2" fill="#F0C46A" />
      <rect x="41.25" y="15.1" width="4" height="23.2" rx="2" fill="#F5906B" />
      <rect x="46.75" y="13.1" width="4" height="13.7" rx="2" fill="#EC6F9B" />
      <rect x="52.25" y="11" width="4" height="4.3" rx="2" fill="#A78BFA" />
    </svg>
  );
}

/** A négy sáv: szkennelés közben mozog. */
export function Bars({ live = false }: { live?: boolean }) {
  return (
    <div className={live ? 'bars live' : 'bars'} aria-hidden="true">
      <i style={{ height: 22, background: '#F0C46A' }} />
      <i style={{ height: 16, background: '#F5906B' }} />
      <i style={{ height: 11, background: '#EC6F9B' }} />
      <i style={{ height: 5, background: '#A78BFA' }} />
    </div>
  );
}
