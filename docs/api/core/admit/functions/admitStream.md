---
title: "Function: admitStream()"
description: "Exported from @adaptate/core/admit."
---

# Function: admitStream()

> **admitStream**(`source`, `manifestOrVerifiers`, `context?`): `Promise`\<[`Result`](../../result/type-aliases/Result.md)\<[`Admitted`](../type-aliases/Admitted.md)\<`Uint8Array`\<`ArrayBufferLike`\>\>, readonly [`VerifyFailure`](../../verify/interfaces/VerifyFailure.md)[]\>\>

## Parameters

### source

`AsyncIterable`\<`Uint8Array`\<`ArrayBufferLike`\>\>

### manifestOrVerifiers

[`VerifyManifest`](../../verify/interfaces/VerifyManifest.md) \| readonly [`Verifier`](../../verify/interfaces/Verifier.md)[]

### context?

`Omit`\<[`VerifyContext`](../../verify/interfaces/VerifyContext.md), `"bytes"`\>

## Returns

`Promise`\<[`Result`](../../result/type-aliases/Result.md)\<[`Admitted`](../type-aliases/Admitted.md)\<`Uint8Array`\<`ArrayBufferLike`\>\>, readonly [`VerifyFailure`](../../verify/interfaces/VerifyFailure.md)[]\>\>
