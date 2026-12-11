import { err, ok, type Result } from "./result.js";
import {
  verifyBuffer,
  verifyStream,
  type VerifyContext,
  type VerifyFailure,
  type VerifyManifest,
  type Verifier,
} from "./verify.js";

declare const admitted: unique symbol;

/** Bytes that passed every check in `admit` or `admitStream`. The brand exists only in the type system. */
export type Admitted<T extends Uint8Array = Uint8Array> = T & {
  readonly [admitted]: "Admitted";
};

/** A write that accepts admitted bytes and rejects a raw `Uint8Array`. */
export type Sink = (bytes: Admitted) => Promise<void>;

function markAdmitted(bytes: Uint8Array): Admitted {
  return bytes as Admitted;
}

export async function admit(
  bytes: Uint8Array,
  manifestOrVerifiers: VerifyManifest | readonly Verifier[],
  context?: Omit<VerifyContext, "bytes">,
): Promise<Result<Admitted, readonly VerifyFailure[]>> {
  let verified = await verifyBuffer(bytes, manifestOrVerifiers, context);
  if (!verified.ok) return err<readonly VerifyFailure[], Admitted>(verified.failures);
  return ok<Admitted, readonly VerifyFailure[]>(markAdmitted(verified.value));
}

export async function admitStream(
  source: AsyncIterable<Uint8Array>,
  manifestOrVerifiers: VerifyManifest | readonly Verifier[],
  context?: Omit<VerifyContext, "bytes">,
): Promise<Result<Admitted, readonly VerifyFailure[]>> {
  let verified = await verifyStream(source, manifestOrVerifiers, context);
  if (!verified.ok) return err<readonly VerifyFailure[], Admitted>(verified.failures);
  return ok<Admitted, readonly VerifyFailure[]>(markAdmitted(verified.value));
}
