import { useCallback, useEffect, useState, type ReactNode } from "react";
import * as api from "./api";
import { Icon, paths } from "./Icons";
import { detectLang, texts, type Lang } from "./i18n";
import { accountName, displayDate, displayTime, folderLabel, providerHost } from "./format";
import { cancel, runInteractive, type Question } from "./session";
import type { FileSettings, Invoice, Schedule, Screen, SettingsShow } from "./types";

type Dialog = {
  title: string;
  text: string;
  label: string;
  cancel?: boolean;
  code?: boolean;
  resolve: (value: unknown) => void;
};

type Trial = { lines: string[]; folder: string } | null;

const emptyMail = {
  host: "",
  port: 587,
  encryption: "starttls",
  username: "",
  from: "",
  to: "",
  notify: null as string | null,
};

export function App() {
  const [lang, setLang] = useState<Lang>(() => detectLang(navigator.language));
  const t = texts[lang];
  const [screen, setScreen] = useState<Screen>("setup");
  const [configured, setConfigured] = useState(false);
  const [settings, setSettings] = useState<SettingsShow | null>(null);
  const [invoices, setInvoices] = useState<Invoice[]>([]);
  const [status, setStatus] = useState<Record<string, unknown> | null>(null);
  const [runs, setRuns] = useState<Record<string, unknown>[]>([]);
  const [schedule, setSchedule] = useState<Schedule | null>(null);
  const [busy, setBusy] = useState(false);
  const [toast, setToast] = useState("");
  const [dialog, setDialog] = useState<Dialog | null>(null);
  const [about, setAbout] = useState<"" | "main" | "lic">("");
  const [code, setCode] = useState("");
  const [selected, setSelected] = useState<number | null>(null);
  const [onlyOpen, setOnlyOpen] = useState(false);
  const [search, setSearch] = useState("");
  const [runSel, setRunSel] = useState(0);
  const [logText, setLogText] = useState<string | null>(null);
  const finder = folderLabel(navigator.userAgent, t);

  const say = (text: string) => {
    setToast(text);
    window.setTimeout(() => setToast(""), 2800);
  };

  const ask = (title: string, text: string, label: string, cancel = true, codeField = false) =>
    new Promise<unknown>((resolve) => setDialog({ title, text, label, cancel, code: codeField, resolve }));

  const handleQuestion = async (question: Question): Promise<unknown> => {
    if (question.kind === "portal_password" || question.kind === "mail_password") {
      const value = window.prompt(question.kind === "mail_password" ? t.mailPassword : t.password) ?? "";
      return value || null;
    }
    if (question.kind === "sms_code") {
      const ok = await ask(t.signInNow, t.smsAsk, t.confirm, true, true);
      return ok ? code : null;
    }
    if (question.kind === "confirmation") {
      const ok = await ask(question.topic ?? t.confirm, question.text ?? "", t.confirm);
      return ok === true;
    }
    return null;
  };

  const refresh = useCallback(async () => {
    try {
      const shown = await api.settingsShow();
      setSettings(shown);
      const ready = shown.settings !== null;
      setConfigured(ready);
      if (!ready) {
        setScreen("setup");
        return;
      }
      try {
        await api.runOnce({ command: "update-database" });
      } catch {
        /* history may still be missing */
      }
      const [st, list, history, sched] = await Promise.all([
        api.runOnce({ command: "status", list: false }),
        api.runOnce({ command: "status", list: true }),
        api.runOnce({ command: "runs", limit: 50 }),
        api.scheduleRead().catch(() => null),
      ]);
      setStatus((st.data as Record<string, unknown>) ?? null);
      setInvoices(api.asInvoices(list.data));
      const runRows = history.data?.runs;
      setRuns(Array.isArray(runRows) ? (runRows as Record<string, unknown>[]) : []);
      setSchedule(sched);
      if (shown.paths.state) setBusy(await api.stateLocked(shown.paths.state));
    } catch (err) {
      say(errorText(err, t.checkFailed));
    }
  }, [t.checkFailed]);

  useEffect(() => {
    void api.systemLanguage().then((value) => {
      const stored = localStorage.getItem("lang") as Lang | null;
      setLang(stored ?? detectLang(value || navigator.language));
    });
    void refresh();
    const close = api.onCloseRequest(() => {
      void ask(t.confirmClose, "", t.close).then((ok) => {
        if (ok) window.close();
      });
    });
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setAbout("");
    };
    window.addEventListener("keydown", onKey);
    return () => {
      void close.then((un) => un());
      window.removeEventListener("keydown", onKey);
    };
  }, [refresh, t.close, t.confirmClose]);

  const go = (next: Screen) => {
    if (!configured && next !== "setup" && next !== "help") {
      say(t.setupFirst);
      return;
    }
    setScreen(next);
  };

  const uncertain = invoices.filter((row) => row.status === "uncertain");
  const missing = invoices.filter((row) => (row.last_error ?? "").toLowerCase().includes("missing"));
  const lastProblem = runs[0]?.result as { problems?: { code: string }[] } | undefined;
  const sms = lastProblem?.problems?.some((p) => p.code === "verification_required" || p.code === "password_missing");
  const mailFail = lastProblem?.problems?.some((p) => p.code === "mail_server_failed");
  const attention = uncertain.length > 0 || sms || mailFail || missing.length > 0 || !!schedule?.broken;

  const shown = invoices.filter((row) => {
    if (onlyOpen && row.status === "sent") return false;
    if (onlyOpen && row.status === "disabled") return false;
    const hay = `${row.issued_on} ${row.account} ${row.number}`.toLowerCase();
    return hay.includes(search.toLowerCase());
  });
  const current = shown.find((row) => row.id === selected) ?? shown[0];

  const fetchNow = async (preview = false) => {
    setBusy(true);
    try {
      const result = await runInteractive(
        { command: "run", dry_run: preview },
        { onQuestion: handleQuestion },
      );
      if (preview) {
        const accounts = (result.data?.accounts as { new?: number }[] | undefined) ?? [];
        const n = accounts.reduce((sum, row) => sum + (row.new ?? 0), 0);
        await ask(t.previewTitle, n ? `${n}` : t.previewEmpty, t.close, false);
      } else if (!result.success) {
        say(result.error?.message ?? t.checkFailed);
      }
      await refresh();
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="im">
      <nav className="im-side" aria-label={t.overview}>
        <h1>
          <img src="/icon.svg" alt="" width={36} height={36} />
          Invoice2mail
        </h1>
        <Nav current={screen} id="overview" label={t.overview} icon={paths.overview} badge={attention} onClick={() => go("overview")} />
        <Nav current={screen} id="invoices" label={t.invoices} icon={paths.invoices} onClick={() => go("invoices")} />
        <Nav current={screen} id="history" label={t.history} icon={paths.history} onClick={() => go("history")} />
        <Nav current={screen} id="setup" label={t.settings} icon={paths.settings} onClick={() => go("setup")} />
        <div style={{ flex: 1 }} />
        <Nav current={screen} id="help" label={t.help} icon={paths.help} onClick={() => go("help")} />
        <label className="im-lang im-sm">
          {t.language}{" "}
          <select
            value={lang}
            onChange={(e) => {
              const next = e.target.value as Lang;
              setLang(next);
              localStorage.setItem("lang", next);
            }}
          >
            <option value="de">{t.languageDe}</option>
            <option value="en">{t.languageEn}</option>
          </select>
        </label>
        <button className="im-link im-sm" onClick={() => setAbout("main")}>
          {t.about}
        </button>
      </nav>

      {screen === "overview" && (
        <main className="im-main">
          <div className="im-col" style={{ gap: 32, maxWidth: 800 }}>
            {busy && <p className="im-st warn">{t.busy}</p>}
            {uncertain[0] && (
              <Alert title={t.brokenTitle} text={t.brokenBody} action={t.showInvoice} onClick={() => { setScreen("invoices"); setSelected(uncertain[0].id); }} />
            )}
            {sms && <Alert title={t.smsTitle} text={t.smsBody} action={t.signInNow} onClick={() => void fetchNow()} />}
            {mailFail && <Alert title={t.mailDown} text="" action={t.sendAgainBtn} onClick={() => void fetchNow()} />}
            {missing[0] && <Alert title={t.pdfMissing} text={t.restorePdf} action={t.whatCanIDo} onClick={() => { setScreen("invoices"); setSelected(missing[0].id); }} />}
            {schedule?.broken && <Alert title={t.scheduleBroken} text="" action={t.repair} onClick={() => setScreen("setup")} />}
            <div className="im-col" style={{ gap: 20 }}>
              <h2 className="big" style={{ display: "flex", gap: 12, alignItems: "center" }}>
                {!attention && schedule?.on && (
                  <span style={{ display: "flex", color: "var(--green)" }}>
                    <Icon d={paths.ok} size={32} />
                  </span>
                )}
                {attention ? t.otherwiseOk : schedule?.on ? t.allGood : t.autoOff}
              </h2>
              <dl style={{ display: "grid", gridTemplateColumns: "max-content minmax(0, 1fr)", gap: "8px 28px", fontSize: 16 }}>
                <dt className="im-mut">{t.auto}</dt>
                <dd>{schedule?.on ? `${t.on}, ${t.daily} ${pad(schedule.hour)}:${pad(schedule.minute)}` : t.off}</dd>
                <dt className="im-mut">{t.lastOk}</dt>
                <dd>{displayTime((status?.last_run as { finished_at?: string } | undefined)?.finished_at)}</dd>
                <dt className="im-mut">{t.nextRun}</dt>
                <dd>{schedule?.on ? `${t.daily} ${pad(schedule.hour)}:${pad(schedule.minute)}` : t.nonePlanned}</dd>
              </dl>
              <div className="im-row">
                <button className={attention ? "im-b" : "im-b pri"} disabled={busy} onClick={() => void fetchNow()}>
                  {busy ? t.fetching : t.fetchNow}
                </button>
                <button className="im-b" disabled={busy} onClick={() => void fetchNow(true)}>
                  {t.preview}
                </button>
                {busy && (
                  <button className="im-b" onClick={() => void cancel()}>
                    {t.cancel}
                  </button>
                )}
              </div>
            </div>
            <div className="im-col" style={{ gap: 14 }}>
              <h3>{t.pathTitle}</h3>
              <div className="im-flow">
                <div className="im-box">
                  <Icon d={paths.cloud} size={26} />
                  <div className="im-lab">{t.fetchedFrom}</div>
                  {(settings?.settings?.accounts ?? []).map((account) => (
                    <div key={account.name}>
                      <strong>{account.name}</strong>
                      <div className="im-mut im-sm">
                        {t.lastInvoice} {displayDate(latest(invoices, account.name))}
                      </div>
                    </div>
                  ))}
                </div>
                <Icon d={paths.arrow} size={22} />
                <div className="im-box">
                  <Icon d={paths.folder} size={26} />
                  <div className="im-lab">{t.savedIn}</div>
                  <strong>{settings?.paths.archive ?? "–"}</strong>
                  {settings?.paths.archive && (
                    <button className="im-b" onClick={() => void api.showInFolder(settings.paths.archive!)}>
                      {finder}
                    </button>
                  )}
                </div>
                <Icon d={paths.arrow} size={22} />
                <div className="im-box">
                  <Icon d={paths.mail} size={26} />
                  <div className="im-lab">{t.sentTo}</div>
                  <strong>{settings?.settings?.mail?.to ?? t.onlySavedOverview}</strong>
                </div>
              </div>
            </div>
          </div>
        </main>
      )}

      {screen === "invoices" && (
        <main className="im-main">
          <div className="im-col" style={{ gap: 22 }}>
            <div className="im-row" style={{ justifyContent: "space-between" }}>
              <h2 className="big">{t.invoices}</h2>
              <input type="search" aria-label={t.search} placeholder={t.search} value={search} onChange={(e) => setSearch(e.target.value)} style={{ width: 200 }} />
            </div>
            <div className="im-row">
              <button className="im-b" aria-pressed={!onlyOpen} onClick={() => setOnlyOpen(false)}>{t.all}</button>
              <button className="im-b" aria-pressed={onlyOpen} onClick={() => setOnlyOpen(true)}>
                {t.unsent} ({invoices.filter((row) => row.status === "pending" || row.status === "uncertain").length})
              </button>
            </div>
            {shown.length === 0 ? (
              <p className="im-mut">{invoices.length === 0 ? t.emptyInvoices : t.emptyFilter}</p>
            ) : (
              <div className="im-split">
                <div style={{ flex: "1.6 1 440px", minWidth: 0 }}>
                  <div className="im-tr im-lab" style={{ cursor: "default", minHeight: 34 }}>
                    <span>{t.date}</span><span>{t.account}</span><span>{t.delivery}</span>
                  </div>
                  {shown.map((row) => (
                    <button key={row.id} className="im-tr" aria-pressed={current?.id === row.id} onClick={() => setSelected(row.id)}>
                      <span>{displayDate(row.issued_on)}</span>
                      <span>{row.account}</span>
                      <Status t={t} row={row} />
                    </button>
                  ))}
                </div>
                {current && settings?.paths.archive && (
                  <InvoiceDetail
                    t={t}
                    row={current}
                    archive={settings.paths.archive}
                    finder={finder}
                    to={settings.settings?.mail?.to ?? ""}
                    onArrived={async () => {
                      await runInteractive({ command: "resolve", id: current.id, sent: true }, { onQuestion: handleQuestion });
                      await refresh();
                    }}
                    onRetry={async () => {
                      await runInteractive({ command: "resolve", id: current.id, sent: false }, { onQuestion: handleQuestion });
                      await refresh();
                    }}
                    onResend={async () => {
                      const ok = await ask(t.resendAsk, `${displayDate(current.issued_on)} → ${current.recipient ?? settings.settings?.mail?.to ?? ""}`, t.sendAgain);
                      if (!ok) return;
                      await runInteractive({ command: "resend", id: current.id }, { onQuestion: handleQuestion });
                      await refresh();
                    }}
                    onSend={async () => {
                      await runInteractive({ command: "send" }, { onQuestion: handleQuestion });
                      await refresh();
                    }}
                  />
                )}
              </div>
            )}
          </div>
        </main>
      )}

      {screen === "history" && (
        <main className="im-main">
          <div className="im-col" style={{ gap: 22 }}>
            <h2 className="big">{t.history}</h2>
            {runs.length === 0 ? (
              <p className="im-mut">{t.historyEmpty}</p>
            ) : (
              <div className="im-split">
                <div style={{ flex: "1.6 1 440px", minWidth: 0 }}>
                  {runs.map((run, index) => (
                    <button key={String(run.id)} className="im-tr run" aria-pressed={runSel === index} onClick={() => setRunSel(index)}>
                      <span>{displayDate(String(run.started_at ?? ""))}</span>
                      <span className="im-mut">{String(run.started_at ?? "").slice(11, 16)}</span>
                      <span>{runLabel(run, t)}</span>
                    </button>
                  ))}
                </div>
                <div className="im-det">
                  <h3>{displayTime(String(runs[runSel]?.started_at ?? ""))}</h3>
                  <p className="im-mut im-sm">{runs[runSel]?.unattended ? t.autoRun : t.manualRun}</p>
                  <p>{runLabel(runs[runSel] ?? {}, t)}</p>
                  {sms && <button className="im-b pri" onClick={() => void fetchNow()}>{t.signInNow}</button>}
                  <button className="im-b" onClick={() => void api.readLog().then(setLogText)}>{t.viewLog}</button>
                </div>
              </div>
            )}
          </div>
        </main>
      )}

      {screen === "setup" && (
        <SetupPage
          t={t}
          configured={configured}
          settings={settings}
          schedule={schedule}
          finder={finder}
          busy={busy}
          onRefresh={refresh}
          onSaved={() => { setConfigured(true); setScreen("overview"); }}
          ask={ask}
          say={say}
          handleQuestion={handleQuestion}
        />
      )}

      {screen === "help" && (
        <main className="im-main">
          <div className="im-col" style={{ gap: 24, maxWidth: 640 }}>
            <h2 className="big">{t.help}</h2>
            <Help title={t.helpHow} text={t.helpHowBody} />
            <Help title={t.helpWhere} text={t.helpWhereBody} />
            <Help title={t.helpSent} text={t.helpSentBody} />
            <Help title={t.helpBroken} text={t.helpBrokenBody} />
            <Help title={t.helpOff} text={t.helpOffBody} />
            <Help title={t.helpLimits} text={t.helpLimitsBody} />
            <Help title={t.helpBackup} text={t.helpBackupBody} />
          </div>
        </main>
      )}

      {dialog && (
        <div className="im-over">
          <div className="im-dlg" role="dialog" aria-modal="true">
            <h2>{dialog.title}</h2>
            <p>{dialog.text}</p>
            {dialog.code && (
              <div className="im-field">
                <label htmlFor="code">{t.smsAsk}</label>
                <input id="code" value={code} onChange={(e) => setCode(e.target.value)} style={{ width: 160 }} />
              </div>
            )}
            <div className="im-row" style={{ justifyContent: "flex-end" }}>
              {dialog.cancel && (
                <button className="im-b" onClick={() => { dialog.resolve(false); setDialog(null); }}>{t.cancel}</button>
              )}
              <button className="im-b pri" onClick={() => { dialog.resolve(dialog.code ? code : true); setDialog(null); }}>{dialog.label}</button>
            </div>
          </div>
        </div>
      )}

      {logText !== null && (
        <div className="im-over" onClick={() => setLogText(null)}>
          <div className="im-dlg" style={{ maxWidth: 720 }} onClick={(e) => e.stopPropagation()}>
            <h2>{t.logFile}</h2>
            <pre style={{ whiteSpace: "pre-wrap", maxHeight: 360, overflow: "auto" }}>{logText || "–"}</pre>
            <button className="im-b" onClick={() => setLogText(null)}>{t.close}</button>
          </div>
        </div>
      )}

      {about && (
        <About about={about} setAbout={setAbout} t={t} version={settings?.program ?? "0.3.0"} />
      )}
      {toast && <div className="im-toast" role="status">{toast}</div>}
    </div>
  );
}

function Nav({ current, id, label, icon, badge, onClick }: { current: Screen; id: Screen; label: string; icon: string; badge?: boolean; onClick: () => void }) {
  return (
    <button className="im-nav" aria-current={current === id ? "page" : undefined} onClick={onClick}>
      <Icon d={icon} />
      <span style={{ flex: 1 }}>{label}</span>
      {badge && <span className="im-badge" aria-label="!" />}
    </button>
  );
}

function Alert({ title, text, action, onClick }: { title: string; text: string; action: string; onClick: () => void }) {
  return (
    <div className="im-alert im-col" style={{ gap: 12 }}>
      <div className="im-st warn" style={{ fontSize: 17 }}>
        <Icon d={paths.warn} size={22} />
        <span>{title}</span>
      </div>
      {text && <p>{text}</p>}
      <div><button className="im-b pri" onClick={onClick}>{action}</button></div>
    </div>
  );
}

function Status({ t, row }: { t: typeof texts.de; row: Invoice }) {
  if (row.status === "uncertain") return <span className="im-st warn"><Icon d={paths.warn} size={18} /><span>{t.interrupted}</span></span>;
  if (row.status === "disabled") return <span className="im-st miss"><Icon d={paths.dash} size={18} /><span>{t.savedOnly}</span></span>;
  if (row.status === "pending") return <span className="im-st miss"><Icon d={paths.dash} size={18} /><span>{t.notSent}</span></span>;
  if (row.status === "sending") return <span className="im-st"><span>{t.sending}</span></span>;
  return <span className="im-st ok"><Icon d={paths.ok} size={18} /><span>{t.sent} {displayDate(row.sent_at)}</span></span>;
}

function InvoiceDetail({ t, row, archive, finder, to, onArrived, onRetry, onResend, onSend }: {
  t: typeof texts.de; row: Invoice; archive: string; finder: string; to: string;
  onArrived: () => Promise<void>; onRetry: () => Promise<void>; onResend: () => Promise<void>; onSend: () => Promise<void>;
}) {
  const pdf = `${archive}/${row.path}`;
  return (
    <div className="im-det">
      <div>
        <h3 style={{ fontSize: 18 }}>{row.account}, {displayDate(row.issued_on)}</h3>
        <p className="im-mut im-sm">Nr. {row.number}</p>
      </div>
      {row.status === "uncertain" && (
        <div className="im-alert im-col" style={{ gap: 12 }}>
          <div className="im-st warn"><Icon d={paths.warn} /><span>{t.interrupted}</span></div>
          <p>{t.brokenBody}</p>
          <div className="im-row">
            <button className="im-b" onClick={() => void onArrived()}>{t.arrived}</button>
            <button className="im-b" onClick={() => void onResend()}>{t.sendAgain}</button>
          </div>
        </div>
      )}
      {row.status === "sent" && <p>{t.sentOn} {displayDate(row.sent_at)} {t.to} {row.recipient ?? to}</p>}
      {row.status === "disabled" && <p>{t.onlySaved}</p>}
      {row.status === "pending" && (
        <div>
          <p>{row.last_error ?? t.notSent}</p>
          <button className="im-b" onClick={() => void onSend()}>{t.sendNow}</button>
        </div>
      )}
      {row.last_error?.toLowerCase().includes("missing") && <p>{t.restorePdf}</p>}
      <div className="im-col" style={{ gap: 10, alignItems: "flex-start" }}>
        <button className="im-b" onClick={() => void api.openPath(pdf)}>{t.openPdf}</button>
        <button className="im-b" onClick={() => void api.showInFolder(pdf)}>{finder}</button>
        {row.status === "sent" && <button className="im-b" onClick={() => void onResend()}>{t.sendAgain}</button>}
        {row.status === "uncertain" && <button className="im-b" onClick={() => void onRetry()}>{t.sendNow}</button>}
      </div>
    </div>
  );
}

function Help({ title, text }: { title: string; text: string }) {
  return (
    <div>
      <h3 style={{ marginBottom: 4 }}>{title}</h3>
      <p>{text}</p>
    </div>
  );
}

function About({ about, setAbout, t, version }: { about: "main" | "lic"; setAbout: (v: "" | "main" | "lic") => void; t: typeof texts.de; version: string }) {
  return (
    <div className="im-over" onClick={() => setAbout("")}>
      <div className={`im-about${about === "lic" ? " lic" : ""}`} role="dialog" tabIndex={-1} onClick={(e) => e.stopPropagation()}>
        {about === "main" ? (
          <>
            <div style={{ display: "flex", justifyContent: "space-between" }}>
              <div>
                <h2>Invoice2mail</h2>
                <p style={{ margin: "2px 0 0", color: "var(--amut)" }}>Version {version}</p>
              </div>
              <img src="/icon.svg" alt="" width={104} height={104} />
            </div>
            <p>Copyright 2026 Raphael Kirchner<br />Based on Papermill, copyright 2026 Ben Scholzen (DASPRiD)<br />Licence: BSD-2-Clause • Icon & photo: all rights reserved<br />
              Powered by <button className="lk" onClick={() => setAbout("lic")}>open source software</button></p>
            <p><button className="lk" onClick={() => void api.openUrl("https://github.com/rphki/invoice2mail")}>github.com/rphki/invoice2mail</button></p>
            <div style={{ position: "relative", marginTop: 20, padding: "18px 94px 0 0", borderTop: "1px solid var(--line)" }}>
              <p style={{ margin: 0 }}>Mit KI-Agenten gebaut. Wie das geht, zeige ich in meinen Workshops: <button className="lk" onClick={() => void api.openUrl("https://rphki.com")}>rphki.com</button></p>
              <p>Beratung für Software- und KI-Projekte: <button className="lk" onClick={() => void api.openUrl("https://customwebcode.com")}>customwebcode.com</button></p>
              <img src="/raphael-kirchner.webp" alt="Raphael Kirchner" style={{ position: "absolute", right: 0, bottom: 0, width: 84, height: 84, borderRadius: "50%" }} />
            </div>
          </>
        ) : (
          <>
            <h2>{t.licenses}</h2>
            <p style={{ color: "var(--amut)" }}>Tauri, React, Vite, lettre, reqwest, sqlx, tokio.</p>
            <div style={{ display: "flex", justifyContent: "flex-end", marginTop: 22 }}>
              <button className="im-b" onClick={() => setAbout("main")}>{t.back}</button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}

function SetupPage({ t, configured, settings, schedule, finder, busy, onRefresh, onSaved, ask, say, handleQuestion }: {
  t: typeof texts.de;
  configured: boolean;
  settings: SettingsShow | null;
  schedule: Schedule | null;
  finder: string;
  busy: boolean;
  onRefresh: () => Promise<void>;
  onSaved: () => void;
  ask: (title: string, text: string, label: string, cancel?: boolean, code?: boolean) => Promise<unknown>;
  say: (text: string) => void;
  handleQuestion: (question: Question) => Promise<unknown>;
}) {
  const initial = settings?.settings;
  const [open, setOpen] = useState([!configured, false, false, false, false]);
  const [provider, setProvider] = useState("o2");
  const [username, setUsername] = useState(initial?.accounts[0]?.username ?? "");
  const [password, setPassword] = useState("");
  const [sms, setSms] = useState("");
  const [needSms, setNeedSms] = useState(false);
  const [accounts, setAccounts] = useState(initial?.accounts ?? []);
  const [found, setFound] = useState<{ issued_on: string; number: string }[]>([]);
  const [since, setSince] = useState(initial?.since ?? initial?.accounts[0]?.since ?? "2026-01-01");
  const [folder, setFolder] = useState(initial?.archive.directory ?? "");
  const [folderOk, setFolderOk] = useState(!!initial?.archive.directory);
  const [mailOn, setMailOn] = useState(!!initial?.mail);
  const [mail, setMail] = useState(initial?.mail ?? emptyMail);
  const [mailOk, setMailOk] = useState(!!initial?.mail);
  const [auto, setAuto] = useState(schedule?.on ?? true);
  const [time, setTime] = useState(`${pad(schedule?.hour ?? 6)}:${pad(schedule?.minute ?? 0)}`);
  const [trial, setTrial] = useState<Trial>(null);
  const [more, setMore] = useState(false);
  const name = accounts[0]?.name ?? accountName(provider, username);

  const draftAccount = () => ({
    provider,
    username,
    since,
  });

  const signIn = async () => {
    const result = await runInteractive(
      { command: "check-account", name, draft: true },
      {
        onQuestion: async (question) => {
          if (question.kind === "settings") return draftAccount();
          if (question.kind === "portal_password") return password;
          if (question.kind === "sms_code") {
            setNeedSms(true);
            return sms || (await ask(t.signInNow, t.smsAsk, t.confirm, true, true));
          }
          return handleQuestion(question);
        },
      },
    );
    if (!result.success) {
      say(result.error?.message ?? t.checkFailed);
      return;
    }
    const invoices = (result.data?.invoices as { issued_on: string; number: string }[]) ?? [];
    setFound(invoices);
    setAccounts([{ name, provider, username, since, send_mail: mailOn }]);
    setNeedSms(false);
    say(`${t.signedIn}, ${invoices.length} ${t.invoicesFound}`);
  };

  const pick = async () => {
    const path = await api.pickFolder();
    if (!path) return;
    const result = await api.runOnce({ command: "check-folder", path });
    if (!result.success) {
      say(result.error?.message ?? t.checkFailed);
      return;
    }
    if (result.data && result.data.empty === false && !configured) {
      say(t.folderNeedEmpty);
      return;
    }
    setFolder(path);
    setFolderOk(true);
  };

  const testMail = async (send: boolean) => {
    const host = providerHost(mail.from || mail.username);
    const next = { ...mail, host: mail.host || host?.host || "", username: mail.username || mail.from, port: host?.port ?? mail.port };
    setMail(next);
    const result = await runInteractive(
      send ? { command: "test-mail" } : { command: "check-mail", draft: true },
      {
        onQuestion: async (question) => {
          if (question.kind === "settings") return next;
          if (question.kind === "mail_password") return password;
          return handleQuestion(question);
        },
      },
    );
    if (!result.success) say(result.error?.message ?? t.checkFailed);
    else {
      setMailOk(true);
      say(send ? t.testSent : t.connOk);
    }
  };

  const file = (): FileSettings => ({
    since,
    state: initial?.state ?? null,
    trial: false,
    archive: { directory: folder },
    mail: mailOn ? { ...mail, username: mail.username || mail.from, from: mail.from || mail.username } : null,
    accounts: accounts.map((account) => ({ ...account, since, send_mail: mailOn ? account.send_mail : false })),
  });

  const save = async () => {
    if (!configured) {
      const n = found.filter((row) => row.issued_on >= since).length;
      const ok = await ask(t.agree, `${n} → ${mailOn ? mail.to : t.onlySavedOverview}`, t.turnOn);
      if (!ok) return;
    }
    const result = await runInteractive(
      { command: "settings-save" },
      {
        onQuestion: async (question) => {
          if (question.kind === "settings") return { revision: settings?.revision ?? null, settings: file() };
          return handleQuestion(question);
        },
      },
    );
    if (!result.success) {
      say(result.error?.message ?? t.checkFailed);
      return;
    }
    const [hour, minute] = time.split(":").map(Number);
    if (auto) {
      await api.scheduleEnable(hour, minute);
      if (!configured) await api.scheduleStart();
    } else {
      await api.scheduleDisable();
    }
    await onRefresh();
    say(t.saved);
    if (!configured) onSaved();
  };

  const runTrial = async () => {
    const trialDir = `${folder}-trial`;
    const trialConfig: FileSettings = {
      ...file(),
      trial: true,
      state: `${settings?.paths.state ?? "state.db"}.trial`,
      archive: { directory: trialDir },
      mail: mailOn ? { ...mail, to: mail.from || mail.username } : null,
    };
    const configPath = `${settings?.paths.config ?? "config.toml"}.trial`;
    const saved = await runInteractive(
      { command: "settings-save" },
      {
        config: configPath,
        onQuestion: async (question) => {
          if (question.kind === "settings") return { revision: null, settings: trialConfig };
          return handleQuestion(question);
        },
      },
    );
    if (!saved.success) {
      say(saved.error?.message ?? t.checkFailed);
      return;
    }
    const result = await runInteractive({ command: "run", dry_run: false }, { config: configPath, onQuestion: handleQuestion });
    setTrial({
      folder: trialDir,
      lines: [
        `${t.signedIn}`,
        result.success ? t.trialOk : result.error?.message ?? t.checkFailed,
        t.trialNote,
      ],
    });
  };

  const missing = [
    accounts.length === 0 && t.accountSec,
    !since && t.sinceSec,
    !folderOk && t.folderSec,
    mailOn && !mailOk && t.mailSec,
  ].filter(Boolean) as string[];

  const toggle = (index: number) => setOpen((cur) => cur.map((v, i) => (i === index ? !v : v)));

  return (
    <div style={{ flex: 1, minWidth: 0, display: "flex", flexDirection: "column" }}>
      <div className="im-main">
        <div style={{ maxWidth: 720 }}>
          <h2 className="big">{configured ? t.settings : t.setupTitle}</h2>
          <p className="im-mut" style={{ margin: "8px 0 18px" }}>{configured ? t.settingsSub : t.setupSub}</p>
          <Section n={1} title={t.accountSec} open={open[0]} sum={accounts[0] ? `${accounts[0].provider}, ${accounts[0].username}` : t.stillOpen} onToggle={() => toggle(0)}>
            {accounts.map((account) => (
              <p key={account.name}><strong>{account.name}</strong> <span className="im-mut">{account.username}</span></p>
            ))}
            <div className="im-field"><label>{t.provider}</label>
              <select value={provider} onChange={(e) => setProvider(e.target.value)} style={{ width: 200 }}>
                <option value="o2">O2</option>
                <option value="vodafone">Vodafone</option>
              </select>
            </div>
            <div className="im-field"><label>{t.username}</label><input value={username} onChange={(e) => setUsername(e.target.value)} style={{ width: 340 }} /></div>
            <div className="im-field"><label>{t.password}</label>
              <div className="im-row">
                <input type="password" value={password} onChange={(e) => setPassword(e.target.value)} style={{ width: 340 }} />
                {!needSms && <button className="im-b pri" disabled={busy} onClick={() => void signIn()}>{t.signIn}</button>}
              </div>
            </div>
            {needSms && (
              <div className="im-field"><label>{t.smsAsk}</label>
                <div className="im-row">
                  <input value={sms} onChange={(e) => setSms(e.target.value)} style={{ width: 140 }} />
                  <button className="im-b pri" onClick={() => void signIn()}>{t.confirm}</button>
                </div>
              </div>
            )}
            <button className="im-b" onClick={() => toggle(1)}>{t.next}</button>
          </Section>
          <Section n={2} title={t.sinceSec} open={open[1]} sum={since ? `${t.loadFrom} ${displayDate(since)}` : t.stillOpen} onToggle={() => toggle(1)}>
            <div className="im-field"><label>{t.loadFrom}</label><input type="date" value={since} onChange={(e) => setSince(e.target.value)} /></div>
            {found.map((row) => (
              <span key={row.number} className={`im-st ${row.issued_on >= since ? "ok" : "miss"}`}>
                <Icon d={row.issued_on >= since ? paths.ok : paths.dash} size={18} />
                <span>{displayDate(row.issued_on)} {row.issued_on < since ? `(${t.beforeDate})` : ""}</span>
              </span>
            ))}
            <button className="im-b" onClick={() => toggle(2)}>{t.next}</button>
          </Section>
          <Section n={3} title={t.folderSec} open={open[2]} sum={folder || t.stillOpen} onToggle={() => toggle(2)}>
            <p>{t.folderAsk}</p>
            {folder ? (
              <div className="im-row"><strong>{folder}</strong><button className="im-b" onClick={() => void pick()}>{t.change}</button></div>
            ) : (
              <button className="im-b pri" onClick={() => void pick()}>{t.pickFolder}</button>
            )}
            {folderOk && <p className="im-st ok"><Icon d={paths.ok} size={18} /><span>{t.folderOk}</span></p>}
            <button className="im-b" onClick={() => toggle(3)}>{t.next}</button>
          </Section>
          <Section n={4} title={t.mailSec} open={open[3]} sum={mailOn ? `${t.to} ${mail.to}` : t.off} onToggle={() => toggle(3)}>
            <div className="im-row">
              <button className="im-sw" role="switch" aria-checked={mailOn} onClick={() => setMailOn(!mailOn)}><span /></button>
              <span>{t.mailSwitch}</span>
            </div>
            {mailOn && (
              <>
                <div className="im-field"><label>{t.sendTo}</label><input type="email" value={mail.to} onChange={(e) => setMail({ ...mail, to: e.target.value })} style={{ width: 340 }} /></div>
                <div className="im-field"><label>{t.mailbox}</label><input type="email" value={mail.from} onChange={(e) => setMail({ ...mail, from: e.target.value, username: e.target.value })} style={{ width: 340 }} /></div>
                <div className="im-field"><label>{t.mailPassword}</label><input type="password" value={password} onChange={(e) => setPassword(e.target.value)} style={{ width: 340 }} /></div>
                <button className="im-link" onClick={() => setMore(!more)}>{t.more}</button>
                {more && (
                  <>
                    <div className="im-field"><label>{t.ownServer}</label><input value={mail.host} onChange={(e) => setMail({ ...mail, host: e.target.value })} /></div>
                    <div className="im-field"><label>{t.notifyAddr}</label><input value={mail.notify ?? ""} onChange={(e) => setMail({ ...mail, notify: e.target.value || null })} /></div>
                  </>
                )}
                <div className="im-row">
                  <button className="im-b" onClick={() => void testMail(false)}>{t.testConn}</button>
                  <button className="im-b" onClick={() => void testMail(true)}>{t.sendTest}</button>
                </div>
              </>
            )}
            <button className="im-b" onClick={() => toggle(4)}>{t.next}</button>
          </Section>
          <Section n={5} title={t.autoSec} open={open[4]} sum={auto ? `${t.daily} ${time}` : t.off} onToggle={() => toggle(4)}>
            <div className="im-row">
              <button className="im-sw" role="switch" aria-checked={auto} onClick={() => setAuto(!auto)}><span /></button>
              <span>{t.autoSwitch}</span>
            </div>
            {auto && (
              <>
                <div className="im-field"><label>{t.dailyAt}</label><input type="time" value={time} onChange={(e) => setTime(e.target.value)} /></div>
                <p className="im-mut im-sm">{t.sleepHint}</p>
              </>
            )}
          </Section>
          {configured && settings && (
            <>
              <div className="im-col" style={{ gap: 14, paddingTop: 30 }}>
                <h3>{t.filesHere}</h3>
                <FileRow name={t.configFile} path={settings.paths.config} finder={finder} />
                <FileRow name={t.database} path={settings.paths.state} finder={finder} />
              </div>
              <div className="im-col" style={{ gap: 10, paddingTop: 30, alignItems: "flex-start" }}>
                <h3>{t.startOver}</h3>
                <p className="im-mut">{t.startOverWarn}</p>
                <button className="im-b" onClick={() => void ask(t.startOverAsk, t.startOverBody, t.startOverYes).then(async (ok) => {
                  if (!ok) return;
                  await runInteractive({ command: "reset", trial: false }, { onQuestion: handleQuestion });
                  await onRefresh();
                })}>{t.reset}</button>
              </div>
            </>
          )}
        </div>
      </div>
      <div className="im-foot">
        {trial && (
          <div className="im-col" style={{ gap: 8, padding: "4px 0 18px", maxWidth: 720 }}>
            <h3>{t.trialOk}</h3>
            {trial.lines.map((line) => <p key={line}>{line}</p>)}
            <div className="im-row">
              <button className="im-b" onClick={() => void api.showInFolder(trial.folder)}>{t.viewPdfs}</button>
              <button className="im-b" onClick={() => void runInteractive({ command: "reset", trial: true }, { config: `${settings?.paths.config}.trial`, onQuestion: handleQuestion }).then(() => setTrial(null))}>{t.discardTrial}</button>
            </div>
          </div>
        )}
        <div className="im-row" style={{ maxWidth: 720 }}>
          <button className="im-b" disabled={missing.length > 0 || busy} onClick={() => void runTrial()}>{t.trial}</button>
          <span style={{ flex: 1 }}>
            {missing.length > 0 && <span className="im-sm">{t.stillMissing}: {missing.join(", ")}</span>}
          </span>
          <button className="im-b pri" disabled={missing.length > 0 || busy} onClick={() => void save()}>
            {configured ? t.saveChanges : t.saveOn}
          </button>
        </div>
      </div>
    </div>
  );
}

function Section({ n, title, open, sum, onToggle, children }: { n: number; title: string; open: boolean; sum: string; onToggle: () => void; children: ReactNode }) {
  return (
    <section className="im-sec">
      <h2 style={{ margin: 0, fontSize: 16 }}>
        <button className="im-head" aria-expanded={open} onClick={onToggle}>
          <span className="im-chev"><Icon d={paths.chev} size={18} /></span>
          <span className="im-num">{n}</span>
          <span className="im-title">{title}</span>
          <span className="im-sum">{open ? "" : sum}</span>
        </button>
      </h2>
      {open && <div className="im-body">{children}</div>}
    </section>
  );
}

function FileRow({ name, path, finder }: { name: string; path: string; finder: string }) {
  return (
    <div className="im-row" style={{ justifyContent: "space-between" }}>
      <div>{name} <span className="im-mut im-sm" style={{ marginLeft: 8 }}>{path}</span></div>
      <button className="im-link" onClick={() => void api.showInFolder(path)}>{finder}</button>
    </div>
  );
}

function latest(invoices: Invoice[], account: string): string | null {
  return invoices.filter((row) => row.account === account).map((row) => row.issued_on).sort().at(-1) ?? null;
}

function errorText(err: unknown, fallback: string): string {
  if (typeof err === "string" && err.trim()) return err;
  if (err instanceof Error && err.message) return err.message;
  return fallback;
}

function pad(n: number): string {
  return String(n).padStart(2, "0");
}

function runLabel(run: Record<string, unknown>, t: typeof texts.de): string {
  const outcome = String(run.outcome ?? "");
  if (outcome === "success") return t.noNew;
  if (!run.finished_at) return t.missedRun;
  return outcome || t.history;
}
