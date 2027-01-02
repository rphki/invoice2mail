export type Screen = "overview" | "invoices" | "history" | "setup" | "help";

export type Json = Record<string, unknown>;

export type CliMessage =
  | { type: "start"; program: string; interface: number }
  | { type: "update"; kind: string; data: Json }
  | {
      type: "question";
      question: number;
      kind: string;
      account?: string;
      rejected?: boolean;
      topic?: string;
      text?: string;
      data?: Json;
    }
  | {
      type: "result";
      success: boolean;
      data?: Json;
      error?: { code: string; message: string };
    };

export type Invoice = {
  id: number;
  account: string;
  provider: string;
  number: string;
  issued_on: string;
  path: string;
  archived_at: string;
  recipient: string | null;
  status: string;
  attempts: number;
  last_attempt_at: string | null;
  sent_at: string | null;
  last_error: string | null;
};

export type AccountSettings = {
  name: string;
  provider: string;
  username: string;
  since: string | null;
  send_mail: boolean;
};

export type MailSettings = {
  host: string;
  port: number;
  encryption: string;
  username: string;
  from: string;
  to: string;
  notify: string | null;
};

export type FileSettings = {
  since: string | null;
  state: string | null;
  trial: boolean;
  archive: { directory: string };
  mail: MailSettings | null;
  accounts: AccountSettings[];
};

export type SettingsShow = {
  revision: string | null;
  settings: FileSettings | null;
  paths: { config: string; archive: string | null; state: string };
  program: string;
};

export type Schedule = {
  on: boolean;
  hour: number;
  minute: number;
  program: string | null;
  ours: boolean;
  broken: boolean;
  other: string | null;
};
