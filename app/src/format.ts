export function displayDate(iso: string | null | undefined): string {
  if (!iso) return "–";
  const day = iso.slice(0, 10);
  const [y, m, d] = day.split("-");
  if (!y || !m || !d) return iso;
  return `${d}.${m}.${y}`;
}

export function displayTime(iso: string | null | undefined): string {
  if (!iso) return "–";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return iso;
  return date.toLocaleString();
}

export function folderLabel(system: string, t: { showFinder: string; showExplorer: string; showFolder: string }): string {
  if (system.includes("Win")) return t.showExplorer;
  if (system.includes("Linux")) return t.showFolder;
  return t.showFinder;
}

export function providerHost(address: string): { host: string; port: number; encryption: string } | null {
  const domain = address.split("@")[1]?.toLowerCase();
  if (!domain) return null;
  const known: Record<string, { host: string; port: number; encryption: string }> = {
    "gmail.com": { host: "smtp.gmail.com", port: 587, encryption: "starttls" },
    "googlemail.com": { host: "smtp.gmail.com", port: 587, encryption: "starttls" },
    "outlook.com": { host: "smtp.office365.com", port: 587, encryption: "starttls" },
    "hotmail.com": { host: "smtp.office365.com", port: 587, encryption: "starttls" },
    "live.com": { host: "smtp.office365.com", port: 587, encryption: "starttls" },
    "gmx.de": { host: "mail.gmx.net", port: 587, encryption: "starttls" },
    "gmx.net": { host: "mail.gmx.net", port: 587, encryption: "starttls" },
    "web.de": { host: "smtp.web.de", port: 587, encryption: "starttls" },
    "icloud.com": { host: "smtp.mail.me.com", port: 587, encryption: "starttls" },
    "me.com": { host: "smtp.mail.me.com", port: 587, encryption: "starttls" },
    "yahoo.com": { host: "smtp.mail.yahoo.com", port: 587, encryption: "starttls" },
    "yahoo.de": { host: "smtp.mail.yahoo.com", port: 587, encryption: "starttls" },
  };
  return known[domain] ?? null;
}

export function accountName(provider: string, username: string): string {
  const local = username.split("@")[0] || "account";
  return `${provider}-${local}`.toLowerCase().replace(/[^a-z0-9._-]+/g, "-");
}
