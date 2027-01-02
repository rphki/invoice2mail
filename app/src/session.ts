import { answer, cancel, onFinished, onMessage, start, type Request } from "./api";
import { enqueueCli } from "./queue";
import type { CliMessage, Json } from "./types";

export type Question = Extract<CliMessage, { type: "question" }>;

export type SessionResult = {
  success: boolean;
  data?: Json;
  error?: { code: string; message: string };
  updates: { kind: string; data: Json }[];
};

export async function runInteractive(
  request: Request,
  options: {
    config?: string;
    onQuestion: (question: Question) => Promise<unknown>;
    onUpdate?: (kind: string, data: Json) => void;
  },
): Promise<SessionResult> {
  const updates: { kind: string; data: Json }[] = [];
  return enqueueCli(() => new Promise((resolve, reject) => {
    let result: SessionResult | undefined;
    let stopMsg: (() => void) | undefined;
    let stopEnd: (() => void) | undefined;
    const done = () => {
      stopMsg?.();
      stopEnd?.();
    };
    onMessage((message) => {
      if (message.type === "update") {
        updates.push({ kind: message.kind, data: message.data });
        options.onUpdate?.(message.kind, message.data);
      }
      if (message.type === "question") {
        void options.onQuestion(message).then((value) => answer(message.question, value));
      }
      if (message.type === "result") {
        result = {
          success: message.success,
          data: message.data,
          error: message.error,
          updates,
        };
      }
    })
      .then((un) => {
        stopMsg = un;
        return onFinished(() => {
          done();
          if (result) resolve(result);
          else reject(new Error("no result"));
        });
      })
      .then(() => start(request, options.config))
      .catch((err) => {
        done();
        reject(err);
      });
  }));
}

export { cancel };
