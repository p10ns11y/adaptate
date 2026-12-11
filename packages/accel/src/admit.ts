import { err, ok, type Result } from "@adaptate/core/result";
import type { Admitted } from "@adaptate/core/admit";

import { verifyInMemory, type VerifyRunOptions } from "./run.js";
import type { PayloadObservation, VerifyManifest, VerifyResult } from "./types.js";

export type AccelVerifyFailure = Exclude<VerifyResult, { ok: true }>;

export async function admit(
  bytes: Uint8Array,
  manifest: VerifyManifest,
  observed: PayloadObservation = {},
  options: VerifyRunOptions = {},
): Promise<Result<Admitted, AccelVerifyFailure>> {
  let verdict = await verifyInMemory(bytes, manifest, observed, options);
  if (!verdict.ok) return err<AccelVerifyFailure, Admitted>(verdict);
  return ok<Admitted, AccelVerifyFailure>(bytes as Admitted);
}
