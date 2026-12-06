# xmip-core-transport-iec-60870-5-104

IEC 60870-5-104 transport: the grid's telecontrol protocol over the Transmission Control Protocol (TCP), port 2404 by the standard. One application service data unit (ASDU), at most 249 bytes, is one Stream; the application protocol control information (APCI) around it, with its sequence numbers, is the transport's, and what the ASDU says is a contract's. A Receive Location listens at its address as the controlled station and hands each information (I) frame's ASDU up; a Send Location connects as the controlling station to the station its target names, says STARTDT (start data transfer) and sends one. A technology of [xmip-core-transport](https://github.com/xmip-io/xmip-core-transport).

A Receive Location keeps its listener, bound as its transport is opened (`Configured::listening`, `transport::serving::Serving`): a peer that connects between two receives is queued and taken by the next. An arrival's origin carries what the APCI knew, `iec104://<peer>?send=5`, and the controlling station's address is the peer the identity gates read.

## Acknowledgement

The controlling station is acknowledged after the whole receive cycle: it
waits for the supervisory (S) frame that acknowledges its I frame. Accepted sends that S
frame. Refused confirms a command (cause activation or deactivation)
negatively: the ASDU mirrored with the confirmation cause and the P/N bit set
(IEC 60870-5-101 section 7.2.3), in an I frame that acknowledges it, so it is
not sent again; a Send Location's send fails permanent there. Any other ASDU
has no negative confirmation in the standard, so Refused acknowledges it with
its S frame: taken and not sent again, the refusal audited in Xmip. Failed
closes the connection unacknowledged, which is how IEC 104 has a controlling
station send what was not acknowledged again; a Send Location's send fails
retryable there. An ASDU let go without a verdict closes the
connection the same way (`transport::answer::Answer`). Each ASDU arrives
whole, and a Receive Location
keeps the controlling stations' connections open between their I frames
(`transport::serving::Serving`), taking the next ASDU from whichever sends
first. A Send Location keeps
its connection to each controlled station (`transport::Pool`), STARTDT said
once and I frame after I frame in sequence on it; a negative confirmation
keeps the connection, and a close unacknowledged ends it, the next send
opening another.

## Security

- **The wire.** In the clear, both sides: plain TCP. A Receive Location listens without the node's guard.
- **What it presents.** Nothing. A Location naming a secret is refused as its node starts.
- **Not spoken yet.** IEC 62351, the standard's Transport Layer Security (TLS) profile and its authentication (open problem 278).

## The declaration

`src/declaration.rs` declares the setting and the scheme `iec104`, which `Configured` reads; the crate builds with its `declaration` feature alone, as the capability's guide says: [The declaration](https://github.com/xmip-io/xmip-core-transport/blob/main/doc/adding-a-transport.md#the-declaration).

| setting | side | default | what it sets |
| --- | --- | --- | --- |
| `timeout` | both | optional | the wait for a connection or a stalled peer; unbounded if absent |

## Not built yet

- A window `k` wider than one: each I frame is acknowledged before the next goes.
- The timeouts `t1` to `t3`.

## Verification

The included workflow is manual-only and calls the versioned shared workflow at
`xmip-io/.github@v1`.
