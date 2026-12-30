# Resume after a link fails

Proposed interface for T-4600. Enable the mode with `serve --resume TIME`.
An authenticated client requests the session protocol at upgrade. Confirm
the version in the 101 (proposed subprotocol: pod-session.v1). Carry the existing pod-session handshake, proof,
offsets and acknowledgements in binary messages after that response.
An ordinary upgrade continues to copy raw bytes.

Use a keeper for each target within the server. Check the token, Origin
and target name for each link. Use `ws_link::Link` as the carrier.
Reserve a slot and replay capacity before accepting a new session. Dial
through the existing owner check once. Store the slot with the target
stream. A resumed link uses that target, including when all slots are
occupied. Limit incomplete handshakes separately. Bound replay memory
across all targets. On link loss, retain the target and its slot until
the resume deadline. Report the number waiting in JSON status. Release
the slot on session end or expiry. During drain, keep a bounded deadline
for held targets. A first implementation requires the client to reach the
same serving process on reconnect.

The keeper implements replay, resume arbitration and expiry. The current
portal copy owns the slot, stall monitor and byte counts until its
WebSocket ends. The session layer needs those resources to follow the
target across links. A WebSocket close ends a link. The session protocol
carries the half-close of the target and the end of the session. Count bytes
when the target accepts or supplies them so that replay does not count twice. The default replay capacity is 4 MiB per session.
Separate keepers need a shared budget. The relay's layer adapter also
depends on the relay's routing and admission code. These changes span
admission, accounting, transport, shutdown and a cooperating client.
Defer implementation. A protocol header alone cannot preserve a stream.

Acceptance trial: exchange distinct byte sequences of 64 MiB in each
direction. Break the carrier for 45 seconds. Resume the same target.
Check each byte and each half-close. Repeat with a full slot table, an
expired session and a concurrent reconnect. Verify that expiry returns
the slot and its replay capacity.
