import type { CSSProperties } from 'react';
import { BRAND_ICONS, type BrandIconDef } from '@/components/mcps/brand-icons-data';
import { cn } from '@/lib/cn';

const HOST_TO_ICON: ReadonlyArray<readonly [string, string]> = [
  ['githubcopilot.com', 'github'],
  ['github.com', 'github'],
  ['linear.app', 'linear'],
  ['sentry.dev', 'sentry'],
  ['atlassian.com', 'atlassian'],
  ['gitlab.com', 'gitlab'],
  ['asana.com', 'asana'],
  ['buildkite.com', 'buildkite'],
  ['circleci.com', 'circleci'],
  ['launchdarkly.com', 'launchdarkly'],
  ['pagerduty.com', 'pagerduty'],
  ['mintlify.com', 'mintlify'],
  ['readme.com', 'readme'],
  ['postman.com', 'postman'],
  ['clerk.com', 'clerk'],
  ['workos.com', 'workos'],
  ['resend.com', 'resend'],
  ['expo.dev', 'expo'],
  ['stackoverflow.com', 'stackoverflow'],
  ['microsoft.com', 'microsoft'],
  ['cloudflare.com', 'cloudflare'],
  ['vercel.com', 'vercel'],
  ['netlify.app', 'netlify'],
  ['railway.com', 'railway'],
  ['render.com', 'render'],
  ['fly.io', 'flydotio'],
  ['digitalocean.com', 'digitalocean'],
  ['pulumi.com', 'pulumi'],
  ['api.aws', 'amazonaws'],
  ['datadoghq.com', 'datadog'],
  ['newrelic.com', 'newrelic'],
  ['supabase.com', 'supabase'],
  ['neon.tech', 'neon'],
  ['pscale.dev', 'planetscale'],
  ['prisma.io', 'prisma'],
  ['upstash.com', 'upstash'],
  ['clickhouse.cloud', 'clickhouse'],
  ['turso.ai', 'turso'],
  ['motherduck.com', 'duckdb'],
  ['posthog.com', 'posthog'],
  ['amplitude.com', 'amplitude'],
  ['mixpanel.com', 'mixpanel'],
  ['algolia.com', 'algolia'],
  ['bigquery.googleapis.com', 'googlebigquery'],
  ['firestore.googleapis.com', 'firebase'],
  ['firebasedataconnect.googleapis.com', 'firebase'],
  ['mapstools.googleapis.com', 'googlemaps'],
  ['developerknowledge.googleapis.com', 'google'],
  ['gmailmcp.googleapis.com', 'google'],
  ['calendarmcp.googleapis.com', 'google'],
  ['drivemcp.googleapis.com', 'google'],
  ['docsmcp.googleapis.com', 'google'],
  ['sheetsmcp.googleapis.com', 'google'],
  ['slidesmcp.googleapis.com', 'google'],
  ['chatmcp.googleapis.com', 'google'],
  ['tasksmcp.googleapis.com', 'google'],
  ['meetmcp.googleapis.com', 'google'],
  ['keepmcp.googleapis.com', 'google'],
  ['classroommcp.googleapis.com', 'google'],
  ['people.googleapis.com', 'google'],
  ['analyticsdata.googleapis.com', 'google'],
  ['googleads.googleapis.com', 'google'],
  ['searchconsole.googleapis.com', 'google'],
  ['home.googleapis.com', 'google'],
  ['colaboratory.googleapis.com', 'google'],
  ['googleapis.com', 'googlecloud'],
  ['notion.com', 'notion'],
  ['slack.com', 'slack'],
  ['hubspot.com', 'hubspot'],
  ['intercom.com', 'intercom'],
  ['airtable.com', 'airtable'],
  ['clickup.com', 'clickup'],
  ['todoist.net', 'todoist'],
  ['basecamp.com', 'basecamp'],
  ['box.com', 'box'],
  ['dropbox.com', 'dropbox'],
  ['calendly.com', 'calendly'],
  ['typeform.com', 'typeform'],
  ['figma.com', 'figma'],
  ['webflow.com', 'webflow'],
  ['framer.com', 'framer'],
  ['miro.com', 'miro'],
  ['elevenlabs.io', 'elevenlabs'],
  ['cloudinary.com', 'cloudinary'],
  ['sanity.io', 'sanity'],
  ['contentful.com', 'contentful'],
  ['storyblok.com', 'storyblok'],
  ['stripe.com', 'stripe'],
  ['paypal.com', 'paypal'],
  ['squareup.com', 'square'],
  ['paddle.com', 'paddle'],
  ['xero.com', 'xero'],
  ['mercadopago.com', 'mercadopago'],
  ['exa.ai', 'exa'],
  ['firecrawl.dev', 'firecrawl'],
  ['tavily.com', 'tavily'],
  ['huggingface.co', 'huggingface'],
  ['apify.com', 'apify'],
  ['replicate.com', 'replicate'],
  ['zapier.com', 'zapier'],
  ['make.com', 'make'],
  ['withwandb.com', 'weightsandbiases'],
  ['wolfram.com', 'wolfram'],
  ['incident.io', 'incident-io'],
  ['astro.build', 'astro'],
  ['openzeppelin.com', 'openzeppelin'],
  ['gitmcp.io', 'git'],
];

function resolveIconDef(
  iconKey?: string | null,
  slug?: string,
  url?: string | null,
): BrandIconDef | null {
  if (iconKey && BRAND_ICONS[iconKey]) {
    return BRAND_ICONS[iconKey];
  }
  if (slug) {
    const clean = slug.toLowerCase();
    const candidates = [clean, clean.replace(/-/g, ''), clean.split('-')[0] ?? ''];
    for (const c of candidates) {
      if (c && BRAND_ICONS[c]) {
        return BRAND_ICONS[c];
      }
    }
  }
  if (url) {
    try {
      const host = new URL(url).hostname.toLowerCase();
      for (const [suffix, key] of HOST_TO_ICON) {
        if (host === suffix || host.endsWith(`.${suffix}`)) {
          const hit = BRAND_ICONS[key];
          if (hit) return hit;
        }
      }
    } catch {
      return null;
    }
  }
  return null;
}

function monogramFor(name: string): string {
  const parts = name
    .replace(/[^a-zA-Z0-9\s]/g, ' ')
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  if (parts.length >= 2) {
    return `${parts[0][0] ?? ''}${parts[1][0] ?? ''}`.toUpperCase();
  }
  const single = parts[0] ?? name;
  return single.slice(0, 2).toUpperCase();
}

export function BrandIcon({
  iconKey,
  slug,
  url,
  name,
  brandColor,
  brandColorDark,
  brandMono,
  size = 'md',
  className,
}: {
  iconKey?: string | null;
  slug?: string;
  url?: string | null;
  name: string;
  brandColor?: string;
  brandColorDark?: string | null;
  brandMono?: boolean;
  size?: 'sm' | 'md';
  className?: string;
}) {
  const def = resolveIconDef(iconKey, slug, url);
  const tileClass = size === 'sm' ? 'h-8 w-8 rounded-md' : 'h-9 w-9 rounded-lg';
  const svgClass = size === 'sm' ? 'h-4 w-4' : 'h-[18px] w-[18px]';

  if (def?.kind === 'multi') {
    return (
      <span
        className={cn(
          'inline-flex shrink-0 items-center justify-center border border-[var(--border)] bg-[var(--surface-subtle)] text-[var(--fg)]',
          tileClass,
          className,
        )}
        aria-hidden="true"
      >
        <svg viewBox={def.vb} className={svgClass} preserveAspectRatio="xMidYMid meet">
          {def.paths.map(([d, fill], idx) => (
            <path key={idx} d={d} fill={fill} />
          ))}
        </svg>
      </span>
    );
  }

  if (def?.kind === 'single') {
    const style: CSSProperties | undefined =
      def.mode === 'mono'
        ? undefined
        : ({
            '--brand-light': def.light,
            '--brand-dark': def.dark ?? def.light,
          } as CSSProperties);

    return (
      <span
        className={cn(
          'inline-flex shrink-0 items-center justify-center border border-[var(--border)] bg-[var(--surface-subtle)]',
          tileClass,
          className,
        )}
        aria-hidden="true"
      >
        <svg
          viewBox="0 0 24 24"
          className={cn(svgClass, def.mode === 'mono' ? 'text-[var(--fg)]' : 'brand-icon')}
          style={style}
          fill="currentColor"
        >
          <path d={def.d} />
        </svg>
      </span>
    );
  }

  const monogramStyle: CSSProperties | undefined =
    brandMono || !brandColor
      ? undefined
      : ({
          '--brand-light': brandColor,
          '--brand-dark': brandColorDark ?? brandColor,
        } as CSSProperties);

  return (
    <span
      className={cn(
        'inline-flex shrink-0 items-center justify-center border border-[var(--border)] bg-[var(--surface-subtle)] font-mono font-semibold tracking-tight select-none',
        tileClass,
        size === 'sm' ? 'text-[10px]' : 'text-[11px]',
        brandMono || !brandColor ? 'text-[var(--fg-muted)]' : 'brand-icon',
        className,
      )}
      style={monogramStyle}
      aria-hidden="true"
    >
      {monogramFor(name)}
    </span>
  );
}
