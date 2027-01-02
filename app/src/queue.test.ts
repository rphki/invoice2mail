import { describe, expect, it } from "vitest";
import { enqueueCli } from "./queue";

describe("enqueueCli", () => {
  it("runs overlapping commands one after another", async () => {
    const order: number[] = [];
    const first = enqueueCli(async () => {
      order.push(1);
      await new Promise((resolve) => setTimeout(resolve, 20));
      order.push(2);
      return "a";
    });
    const second = enqueueCli(async () => {
      order.push(3);
      return "b";
    });
    await expect(Promise.all([first, second])).resolves.toEqual(["a", "b"]);
    expect(order).toEqual([1, 2, 3]);
  });

  it("starts the next command after a failure", async () => {
    const failed = enqueueCli(async () => {
      throw new Error("busy");
    });
    const next = enqueueCli(async () => "ok");
    await expect(failed).rejects.toThrow("busy");
    await expect(next).resolves.toBe("ok");
  });
});
