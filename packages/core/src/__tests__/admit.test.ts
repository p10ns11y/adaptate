import { access, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, expectTypeOf, it } from "vitest";

import {
  admit,
  admitStream,
  type Admitted,
  type Sink,
} from "../admit";
import { isResult } from "../result";
import { verifyBuffer, type VerifyFailure, type Verifier } from "../verify";

let encoder = new TextEncoder();
let payload = encoder.encode("adaptate-admit");

async function sha256(bytes: Uint8Array): Promise<string> {
  let digest = new Uint8Array(await crypto.subtle.digest("SHA-256", new Uint8Array(bytes)));
  let hex = "";
  for (let byte of digest) hex += byte.toString(16).padStart(2, "0");
  return hex;
}

describe("admit", () => {
  it("returns the same bytes on the ok track when every check passes", async () => {
    let digest = await sha256(payload);
    let manifest = { hash: { value: digest }, size: payload.byteLength };
    let verified = await verifyBuffer(payload, manifest);
    let admitted = await admit(payload, manifest);
    expect(isResult(admitted)).toBe(true);
    expect(admitted.ok).toBe(true);
    if (!admitted.ok || !verified.ok) return;
    expect(admitted.value).toBe(payload);
    expect(admitted.value).toBe(verified.value);
    expect(Object.getOwnPropertySymbols(admitted.value)).toEqual([]);
    expectTypeOf(admitted.value).toEqualTypeOf<Admitted>();
    let stored: Admitted | undefined;
    let sink: Sink = async (bytes) => {
      stored = bytes;
    };
    await sink(admitted.value);
    expect(stored).toBe(payload);
    expect((await admit(payload, manifest)).map((bytes) => bytes.byteLength)).toMatchObject({
      ok: true,
      value: payload.byteLength,
    });
  });

  it("accepts a verifier list and forwards context", async () => {
    let verifier: Verifier = {
      check: "name",
      verify: ({ bytes, name }) =>
        name === "payload.bin"
          ? { ok: true, value: bytes }
          : { ok: false, failures: [{ check: "name", message: "name did not match." }] },
    };
    let named = await admit(payload, [verifier], { name: "payload.bin" });
    expect(named.ok && named.value).toBe(payload);
    let mismatch = await admit(payload, [verifier], { name: "other.bin", mime: "text/plain" });
    expect(mismatch.ok).toBe(false);
  });

  it("fails closed on an empty manifest and writes nothing when the hash is wrong", async () => {
    let directory = await mkdtemp(join(tmpdir(), "adaptate-admit-"));
    let target = join(directory, "payload.bin");
    let calls = 0;
    let sink: Sink = async (bytes) => {
      calls += 1;
      await writeFile(target, bytes);
    };
    try {
      let empty = await admit(payload, {});
      expect(empty).toMatchObject({
        ok: false,
        error: [{ check: "custom", message: "No verification checks were provided." }],
      });
      if (empty.ok) await sink(empty.value);
      expect(calls).toBe(0);

      let failed = await admit(payload, { hash: { value: "00" } });
      expect(failed.ok).toBe(false);
      if (!failed.ok) {
        expectTypeOf(failed.error).toEqualTypeOf<readonly VerifyFailure[]>();
        // @ts-expect-error the error branch carries no Admitted value
        void failed.value;
      }
      if (failed.ok) await sink(failed.value);
      expect(calls).toBe(0);
      await expect(access(target)).rejects.toMatchObject({ code: "ENOENT" });

      let raw: Uint8Array = payload;
      // @ts-expect-error a sink accepts Admitted bytes, not a raw Uint8Array
      let rejected: Parameters<Sink>[0] = raw;
      void rejected;
    } finally {
      await rm(directory, { recursive: true, force: true });
    }
  });
});

describe("admitStream", () => {
  it("returns the collected buffer when the stream matches", async () => {
    let digest = await sha256(payload);
    async function* parts() {
      yield payload.slice(0, 4);
      yield payload.slice(4);
    }
    let admitted = await admitStream(parts(), { hash: { value: digest }, size: payload.byteLength });
    expect(admitted.ok).toBe(true);
    if (!admitted.ok) return;
    expect(admitted.value).toEqual(payload);
    expect(admitted.value).not.toBe(payload);
    expect(admitted.value).toBeInstanceOf(Uint8Array);
  });

  it("fails closed for an empty check list and a bad hash", async () => {
    async function* parts() {
      yield payload;
    }
    let empty = await admitStream(parts(), []);
    expect(empty).toMatchObject({
      ok: false,
      error: [{ check: "custom", message: "No verification checks were provided." }],
    });
    let failed = await admitStream(parts(), { hash: { value: "ff" } }, { mime: "application/octet-stream" });
    expect(failed.ok).toBe(false);
    if (!failed.ok) {
      // @ts-expect-error the error branch carries no Admitted value
      void failed.value;
    }
    expect((await admitStream(parts(), {})).recover(() => "closed")).toMatchObject({
      ok: true,
      value: "closed",
    });
  });

  it("returns err when the source throws after a chunk and does not call the sink", async () => {
    async function* parts() {
      yield payload.slice(0, 4);
      throw new Error("stream closed early");
    }
    let calls = 0;
    let sink: Sink = async () => {
      calls += 1;
    };
    let failed = await admitStream(parts(), { size: payload.byteLength });
    expect(failed).toMatchObject({
      ok: false,
      error: [{ check: "custom", message: "stream closed early" }],
    });
    if (failed.ok) await sink(failed.value);
    expect(calls).toBe(0);
  });
});
