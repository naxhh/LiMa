import type { ReactNode } from 'react';
import { browser } from 'wxt/browser';

const ICONS: Record<string, ReactNode> = {
  gear: (
    <g fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3h0a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5h0a1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8v0a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
    </g>
  ),
  check: (
    <g fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="12" r="9" />
      <path d="m8 12.5 2.8 2.8L16 9.5" />
    </g>
  ),
  alert: (
    <g fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <path d="M12 3 2.5 20h19z" />
      <path d="M12 10v4M12 17.5v.01" />
    </g>
  ),
  info: (
    <g fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11v5M12 7.5v.01" />
    </g>
  ),
};

export function Icon({ name, size = 16 }: { name: keyof typeof ICONS; size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      {ICONS[name]}
    </svg>
  );
}

export function Banner({
  tone = 'info',
  title,
  children,
  actions,
}: {
  tone?: 'ok' | 'warn' | 'err' | 'info';
  title: string;
  children?: ReactNode;
  actions?: ReactNode;
}) {
  const icon = tone === 'ok' ? 'check' : tone === 'info' ? 'info' : 'alert';
  return (
    <div className={`banner ${tone === 'info' ? '' : tone}`} role={tone === 'err' ? 'alert' : undefined}>
      <Icon name={icon} />
      <div>
        <b>{title}</b>
        {children && <p>{children}</p>}
        {actions && <div className="acts">{actions}</div>}
      </div>
    </div>
  );
}

export function Shell({ host, ok = true, children, footer }: { host?: string | null; ok?: boolean; children: ReactNode; footer?: ReactNode }) {
  return (
    <div className="popup">
      <div className="p-head">
        <div className="logo">
          <img src="/logo.svg" alt="" width={20} height={20} />
          Lima
        </div>
        {host && (
          <span className="host" title={host}>
            <span className={`dot ${ok ? '' : 'bad'}`} />
            {host.replace(/^https?:\/\//, '')}
          </span>
        )}
        <button className="icon-btn" style={host ? undefined : { marginLeft: 'auto' }} aria-label="Options" onClick={() => void browser.runtime.openOptionsPage()}>
          <Icon name="gear" />
        </button>
      </div>
      <div className="p-body">{children}</div>
      {footer && <div className="p-foot">{footer}</div>}
    </div>
  );
}

export function openTab(url: string) {
  void browser.tabs.create({ url });
}

export function Spinner() {
  return <div className="spinner" role="status" aria-label="Loading" />;
}
