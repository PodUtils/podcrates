# pod-netstack

The userspace TCP and UDP stack, on smoltcp 0.14: the stack of podnet's
virtual network (`PodUtils/podnet:crates/podnet-vnet`), as
PodUtils/podnet#427 cut it.

A `NetStack` owns a private IPv4 and IPv6 subnet and runs the TCP and UDP
state machines of smoltcp for it in a task of tokio. Its link layer is a
pair of packet queues in the process, so the stack makes no `AF_INET` call
of the kernel. On the loopback, the stack talks to itself; over a link, a
pump of the consumer moves its packets to a real byte stream (a unix
socket, a QUIC stream, a WebSocket, a TUN).

The policy is the consumer's: the admit of a target, a UDP service at the
gateway and a tap of each packet are traits that the consumer implements.
The crate reads no environment variable, prints nothing (diagnostics go to
`tracing`) and keeps no global state.

**Build setting.** The stack owns more than the two addresses that smoltcp
allows by default. Each binary that links the crate sets this line in its
`.cargo/config.toml`; Cargo does not read the configuration of a
dependency, and a build with less fails at compile time:

```toml
[env]
SMOLTCP_IFACE_MAX_ADDR_COUNT = "8"
```

## API

| Item | Contents |
| --- | --- |
| `NetStack` | `loopback()`, `loopback_with(config)`, `over_link(config)` (each spawns its reactor: call it in a runtime of tokio); `listen`, `connect`, `connect_from`, `bind_udp` (each takes `impl Into<SocketAddr>`); `listen_any(port)`, `bind_udp_any(port)` (on each address: the section "Any IP"); a UDP bind of port 0 takes a free port (the section "UDP"); `link_in`, `link_out` (the queues of a pump); `stats`, `device_stats`, `socket_count` (live and peak); `take_events`; `shutdown`; `Drop` stops the reactor; `reset_all(reason)` and `resetter() -> StackReset` (the section "Close"); `stop_reason`, `stopped()` (a future of the cause of the stop of the reactor, also a panic). |
| `StackConfig` | The settings (below). |
| `StackEvent` | `ListenerBound`, `Accepted`, `Connected`, `Refused`, `Closed`, `Datagram`. |
| `NetStats`, `NetStatsSnapshot` | `accepted`, `connected`, `refused`, `closed`, `datagrams`, `dropped` (an inbound SYN that the stack dropped at `max_connections`; the peer sends it again), `udp_rx_dropped`, `udp_tx_dropped`, `udp_oversize` (the section "UDP"), `buffers_reused` (the sockets that took the memory of a closed one), `panics` (the section "The net under the reactor"). |
| `panic_is_caught()` | True while this thread runs in the net: a panic hook asks it before it ends the process. |
| `TcpStream` | `AsyncRead`, `AsyncWrite`; `established()` (the handshake, or `ConnectionRefused`, `ConnectionReset`, `TimedOut`), `local_addr`, `peer_addr`, `set_nodelay`, `shutdown` (a FIN after the queued data; the read side stays open), `close` (the section "Close"), `abort` (a RST), `reset_when_sent` (a RST after the peer acknowledged each byte: the section "Close"), `reset_handle() -> StreamReset` (the same call for a stream in a box or in a copy), `closed()` (a future of the end: `Closed::Reset`, `TimedOut` or `Done`). A RST of the peer reads as `ConnectionReset` after the bytes that came before it; so does the end of the stream by the stack (`reset_all`, the stop of the reactor), with its cause. |
| `TcpListener` | `accept`, `local_addr` (`[::]:port` on each address), `close` (the section "Close"). |
| `UdpSocket` | `send_to(buf, remote)`; `send_to_from(buf, remote, source: IpAddr)` (from an address that the stack need not own; the port of the socket); `recv_from(buf) -> (n, from)`; `recv_from_to(buf) -> (n, from, to)` (`to`: the destination of the datagram); `local_addr` (`[::]:port` on each address); `max_datagram(to)`; `into_datagrams`. A remote of the other family than the source, and a datagram over `max_datagram`, are `InvalidInput`. A drop sends the queued datagrams, then frees the port. |
| `UdpDatagrams` | A UDP socket as `pod_core::Datagrams` (QUIC, a DNS client over the stack). `Transmit::src_ip` is the source of the datagram; `RecvMeta::dst_ip` is its destination. `try_send` does not wait: a full queue to the stack drops the datagram (`udp_tx_dropped`). `max_datagram(to)`; `may_fragment` is `IPV4_FRAGMENTATION`. |
| `Clock` | The monotonic clock in milliseconds of smoltcp. |
| `Subnet` | The address plan: `v4`/`v4_prefix`, `v6`/`v6_prefix`, `gateway_v4`, `gateway_v6`, `gateway_for`, `contains`, `prefix_for`. Default `10.66.0.0/24` and `fd00:66::/64`. |
| `device` | `LinkDevice` (`loopback`, `tunnel`, `tunnel_bounded`, `link`, `with_inbound_limit`, `with_stats`, `with_max_burst`, `with_checksum(ChecksumCapabilities)`, `add_local`), its tokens `LinkRx`, `LinkTx`; `PacketQueue` (bounded, with a waker); `DeviceStats`, `DeviceStatsSnapshot`; `LINK_OUTBOUND` (512), `LINK_INBOUND` (4096); `RecordingDevice`, `PacketTap`, `Direction`. |
| `hooks` | `Admit`, `GatewayService`, `GATEWAY_DATAGRAM` (1232). |
| `guard` | `verdict(frame, &HostAddrs, &Options) -> Verdict`, `verdict_ip(packet, ..)`; `Verdict` (`Pass`, `Dns`, `Drop(Reason)`), `Reason` (`words`), `HostAddrs`, `Network` (`slirp()`), `Options`, `Forward`, `Proto`; `guard::stream`: `read_frame`, `write_frame`, `pump`, `serve` (unix), `PumpStats`, `MAX_FRAME` (the section "The guard"). |
| `MAX_ADDRESSES` | `smoltcp::config::IFACE_MAX_ADDR_COUNT` of the build (8 or more). |
| `IPV4_FRAGMENTATION` | True with the feature `ipv4-fragmentation`. |
| `smoltcp` | The re-export of the fork `pod-smoltcp`, so that a consumer names one version. |

## The hooks

| Trait | Called | podnet |
| --- | --- | --- |
| `Admit::admits(&self, target: SocketAddr) -> bool` | At each listen, connect and UDP bind (a refusal is `PermissionDenied`; a listen or a bind on each address gives `[::]:port`), and at each UDP send (a refused datagram is dropped and counted in `refused`). No admit: each target in the subnet. A closure `Fn(SocketAddr) -> bool` is an `Admit`. | `Acl` (`Acl::allows`) |
| `GatewayService::port(&self) -> u16`, `GatewayService::answer(&self, from: SocketAddr, request: &[u8]) -> Option<Vec<u8>>` | The stack owns the IPv4 gateway, binds `port` there and gives each datagram (at most `GATEWAY_DATAGRAM` bytes; a longer one is dropped and counted in `udp_rx_dropped`) to `answer`, at the packet that brings it; `None` sends nothing. It runs in the task of the stack. An answer that finds the send buffer full (more than `udp_packets` requests in one pass) is dropped and counted in `udp_tx_dropped`. | `Resolver` (port 53, `Resolver::handle`) |
| `PacketTap::packet(&self, direction: Direction, packet: &[u8])` | `RecordingDevice<D, T>` wraps a device and calls the tap for each packet, `Inbound` (link to stack) and `Outbound` (stack to link). A closure `Fn(Direction, &[u8])` is a `PacketTap`. | `Recorder` (the pcap and JSON capture stay in podnet) |

## The guard

A user-mode network (libslirp, passt, the stack of podnet) opens each flow
of a guest from the stack of the host, so a guest reaches the services of
the host on its loopback and its own addresses. `guard::verdict` reads one
Ethernet frame of the guest and keeps no state:

| Destination | Verdict |
| --- | --- |
| `127.0.0.0/8`, `::1` | `Drop(Loopback)` |
| `0.0.0.0/8`, `::/96` | `Drop(Unspecified)` |
| The prefixes of `Network` (libslirp: `10.0.2.0/24`, `fec0::/64`) | `Drop(Network)` |
| An address of `HostAddrs` | `Drop(HostAddress)` |
| An IPv4 address of a row above in NAT64 (`64:ff9b::/96`) or 6to4 (`2002::/16`) | the verdict of its row |
| `169.254.0.0/16`, `fe80::/10` | `Drop(LinkLocal)` |
| `255.255.255.255`; `224.0.0.0/4`, `ff00::/8` | `Drop(Broadcast)`; `Drop(Multicast)` |
| A resolver of `Network`, TCP or UDP port 53 (or a later fragment) | `Dns` |
| Each other address | `Pass` |

ARP, the neighbor discovery of IPv6 (ICMPv6 133 to 137), UDP port 67 to an
IPv4 gateway or to the broadcast address (DHCP), an address and port of
`Options::allow` and a reply from the port of a `Forward` (a TCP segment
that is not a SYN with no ACK) pass. Another EtherType (also a VLAN tag),
a packet whose IP version is not that of its EtherType, an IPv4 fragment
with IP options (libslirp reads the ports of a reassembled datagram at the
header length of its last fragment) and a packet that the guard cannot read
drop. An IPv4 address in an IPv6
address (`::ffff:a.b.c.d`) counts as the IPv4 address. `Options::open_host`
passes each frame. The addresses of the host come from
`pod_hostprobe::net::local_addrs` (`local_v4` of `/proc/net/fib_trie` and
`local_v6` of `/proc/net/if_inet6`). The host gets new addresses while a
guest runs: `guard::HostWatch::new(every, read)` reads them at the start (an
error stops the start) and again when the last read is older than `every`,
and `HostWatch::verdict` gives the verdict with them.

`guard::stream::pump(from, to, decide, on_drop)` moves the frames of QEMU (a
4-byte length in network order, then the frame) from one byte stream to the
other and writes each frame that passes. It blocks: run it on a thread. With
QEMU, a `filter-redirector` with `queue=rx` on the netdev of the user-mode
network sends each frame of the guest to the pump (`outdev`) and takes the
frames that pass back (`indev`):

```text
-netdev user,id=net0,host-loopback=off,...
-device virtio-net-pci,netdev=net0
-chardev socket,id=guard-out,path=RUN/guard-out.sock
-chardev socket,id=guard-in,path=RUN/guard-in.sock
-object filter-redirector,id=guard,netdev=net0,queue=rx,outdev=guard-out,indev=guard-in
```

`guard::stream::serve(outdev, indev, decide, on_drop)` takes the two
connections of QEMU on two unix listeners that the caller binds before it
starts QEMU (QEMU is the client of each chardev), then pumps. The frames
from the network to the guest do not pass the guard. When the pump stops,
the guest has no network.

## Settings

`StackConfig`; the default is podnet's.

| Field | Default | What |
| --- | --- | --- |
| `subnet` | `10.66.0.0/24`, `fd00:66::/64` | The private address space; a connect or a bind outside it is `AddrNotAvailable`. |
| `local_v4`, `local_v6` | `10.66.0.2`, `fd00:66::2` | The addresses of the stack. |
| `mtu` | 1280 | The MTU of the link (at least 576). `StackConfig::max_datagram(to)` gives the largest UDP payload for it (the section "UDP"). |
| `tcp_buffer` | 64 KiB | The send and the receive buffer of each TCP socket. |
| `udp_packets`, `udp_payload` | 64, 64 KiB | The buffers of each UDP socket, and the bound of its backlog (the section "UDP"). |
| `max_connections` | 4096 | The TCP connections at one time, open and half-open. A connect past it is `WouldBlock`; a SYN past it waits (the section "Listeners"). |
| `admit` | none | `Option<Arc<dyn Admit>>`. |
| `gateway_service` | none | `Option<Arc<dyn GatewayService>>`. |
| `random_seed` | the time | The seed of the numbers of IPv4 fragments. The first sequence numbers of TCP (RFC 6528) and the ephemeral ports (RFC 6056) have keys of their own, from the random source of the system. A system that gives none leaves this seed for them. |
| `max_poll_interval` | 100 ms | The longest sleep of the reactor. |
| `any_ip` | false | Take each packet, also to an address that the stack does not own (`Interface::set_any_ip`). |
| `checksum` | `Checksum::Both` for each protocol | The checksums that the stack computes and verifies (`LinkDevice::with_checksum`). |
| `linger` | 60 s | The longest time that a dropped or closed stream waits for a peer that makes no progress (the section "Close"). |
| `congestion_control` | `CongestionControl::None` | The congestion controller of each TCP socket: none, Reno or CUBIC (the section "The congestion controllers"; podnet's `--cc`). |
| `max_burst` | none | The burst limit of the link in segments (`LinkDevice::with_max_burst`); smoltcp clamps the TCP window that the stack advertises to it (PodUtils/podnet#100; podnet's `PODNET_WARP_TCP_BURST`). |
| `link_stats` | none | `Option<Arc<DeviceStats>>`: the counters of the link, shared with other stacks (`LinkDevice::with_stats`); `device_stats` reads them. None: the counters of this stack. |
| `tcp_timeout` | none | The time limit of each TCP socket with no packet of its peer: a connect, data with no ACK, a keepalive with no answer (smoltcp's `set_timeout`). Then smoltcp aborts the socket, and the app reads `TimedOut` (the section "Close"). smoltcp counts it on an idle connection too: give a shorter `tcp_keepalive`. |
| `tcp_keepalive` | none | The interval of the TCP keepalive of an idle connection (smoltcp's `set_keep_alive`). |
| `nodelay` | false | No Nagle on each TCP socket (`TCP_NODELAY`); `TcpStream::nodelay` says it, and `set_nodelay` changes it for one stream. |

## Features

| Feature | What |
| --- | --- |
| `ipv4-fragmentation` | The IPv4 fragmentation of smoltcp (`proto-ipv4-fragmentation`, `fragmentation-buffer-size-65536`): a UDP datagram to IPv4 holds up to 65507 bytes in both directions over each MTU. Each interface of smoltcp in the binary then holds a buffer of 64 KiB for the fragments that it sends. smoltcp puts together one datagram at a time, and a lost fragment holds that place for 60 s; a binary that needs more sets `SMOLTCP_REASSEMBLY_BUFFER_COUNT` in the `[env]` table of its `.cargo/config.toml`. Off by default (call C85). Turn on this feature, not the feature of smoltcp: the stack reads its own feature for `max_datagram`. |

## The read side of a TCP stream

* An event to the app holds at most 64 KiB (`APP_CHUNK`): a packet of the
  largest MTU is one allocation and one message.
* The bound of a slow reader is in bytes: the app of one connection holds at
  most 256 KiB (`APP_BYTES`), in the channel and in the stream. The other
  bytes stay in the socket, so the window of the peer closes
  (`an_app_that_reads_nothing_holds_a_bound_of_bytes_in_few_events`; the
  plant `netstack-slow-reader-has-no-bound`). The read that makes room kicks
  the reactor.
* A read fills its buffer from the events that are there, and waits only
  when it has no byte. An idle stream holds no buffer
  (`a_read_takes_what_is_there_and_an_idle_stream_keeps_no_buffer`; the
  plant `netstack-read-gives-one-event`).
* The end (a FIN or a reset) comes after each byte, also after the bytes
  that wait in the socket (`the_end_comes_in_the_read_after_the_bytes`,
  `a_reset_after_a_full_channel_reads_as_a_reset`; the plant
  `netstack-end-before-the-bytes-of-the-socket`). It waits for a place in the
  channel (`an_end_behind_a_channel_of_small_events_is_not_lost`; the plants
  `netstack-reset-with-no-room` and `netstack-clean-end-with-no-room`).

## The memory of a stack

* The packets of the link, the events to the app and the bytes of its writes
  take their buffers from one pool (`Buffers`, `NetStack::buffers`), in
  classes of a power of two from 512 bytes to 64 KiB. A new buffer of 64 KiB
  for each packet costs more than the work on the packet: the allocator of
  musl maps it, the kernel fills 16 pages, and the free unmaps it. A pump
  takes the buffer of each inbound packet from the pool and gives each
  outbound packet back; a pump that does not works too
  (`a_transfer_uses_its_buffers_again_and_gives_them_back`).
* The pool holds at most 2 MiB of free buffers. Each second the reactor drops
  the ones that nobody took since the second before, so an idle stack holds
  none (`a_pool_has_a_bound_and_an_idle_pool_gets_empty`; the plant
  `netstack-pool-has-no-bound`).
* On Linux, each buffer of a TCP socket from 128 KiB up is a range of its own
  (`mmap`, no huge pages): a page costs memory when the connection uses it
  first. `tcp_buffer` is the upper bound, and the advertised window is whole
  from the start (`an_open_connection_costs_the_pages_that_it_used`: 300
  connections of 2 MiB in less than 40 MiB). It does not depend on the
  allocator, which can write the zeros of each buffer. The receive ring of
  smoltcp passes over its whole buffer: a connection that received
  `tcp_buffer` bytes holds them until it closes.
* The heap holds the buffer on another system, below 128 KiB, past 16,384
  ranges of the process (a kernel counts the maps), and when the kernel gives
  no range. The tests run the streams in both forms
  (`a_large_buffer_carries_a_stream_in_both_forms`).
* A closed connection leaves its ranges and its heap buffers from 64 KiB
  to less than 128 KiB for the next connection:
  at most 16 MiB, and at most 3 s with no use
  (`the_free_ranges_have_a_bound_and_go_with_no_use`; the plant
  `netstack-ranges-have-no-bound`). They hold the bytes of the closed
  connection. smoltcp gives an app only the bytes that a segment of its own
  connection wrote, also behind a gap
  (`a_connection_never_sees_the_bytes_of_the_one_before_it`).
  `NetStats::buffers_reused` counts the sockets that took a returned buffer.
* The buffer of a socket owns its range (`RingBuffer::with_owner` of the fork),
  and each slice borrows it: no code of the reactor can use a range after its
  end, or give one range to two sockets. The unsafe code is the private module
  `map` in `stack/ring.rs`: the map, the two slices and the unmap. A socket that
  a panic left gives its range to the kernel, and never to another socket
  (`a_buffer_owns_its_memory`,
  `the_memory_of_a_socket_that_a_panic_left_is_not_used_again`).

## UDP

T-257 to T-259 (PodUtils/podnet#464):

* **The bound of a slow reader.** The reactor takes each datagram out of
  smoltcp at once, at the packet that brings it, into the backlog of its
  socket; the receive buffer of smoltcp thus never fills and drops a
  datagram with no count. The backlog goes into the channel to the app (64
  datagrams) while the channel has room: a place first, then the datagram.
  A socket whose app reads nothing thus keeps 64 datagrams in the channel
  and at most `udp_packets` datagrams and `udp_payload` bytes in its
  backlog, in order; the next read of the app kicks the reactor
  (`a_burst_with_no_reader_keeps_each_datagram_that_fits`: 128 of 500).
* **The counters.** `udp_rx_dropped`: an inbound datagram past the
  backlog, or a request to the gateway service over `GATEWAY_DATAGRAM`.
  `udp_tx_dropped`: a `UdpDatagrams::try_send` that found the queue to the
  stack full, or an answer of the gateway service that found its send
  buffer full. `udp_oversize`: a datagram over what the stack can carry
  (below). A `UdpSocket::send_to` that finds the send buffer of smoltcp
  full waits (the queue to the stack fills, and the send waits for room):
  it loses nothing. `rx_dropped` of the device counts a packet that the
  inbound queue of the link could not take.
* **The size.** `StackConfig::max_datagram(to)` (also on `UdpSocket` and
  `UdpDatagrams`): IPv6 `mtu - 48` (smoltcp does not fragment IPv6); IPv4
  `mtu - 28`, or 65507 with the feature `ipv4-fragmentation`; each at most
  `udp_payload`. A send over it is `InvalidInput` and counted in
  `udp_oversize` (1252 and 1232 bytes at MTU 1280); smoltcp alone would
  take the send and drop the packet. Inbound: with no reassembly (IPv6;
  IPv4 with no feature), the stack drops each IPv4 fragment before smoltcp
  (smoltcp would read it as a whole packet), and counts the first fragment
  of a datagram to a socket of the stack in `udp_oversize`; smoltcp answers
  an IPv6 fragment with an ICMPv6 error.
* **The drop.** The drop of a `UdpSocket` or a `UdpDatagrams` sends the
  datagrams that it queued, then frees its smoltcp socket and its port. A
  link that takes nothing for `StackConfig::linger` frees it too.
* **Port 0** (T-589, PodUtils/podnet#552). `bind_udp` and `bind_udp_any`
  with port 0 take a free port of the dynamic range, 49152 to 65535. The
  first port to try follows from the id of the socket and the key of the
  stack; a port that a socket holds, also one that drains its
  queue, moves the choice to the next port. `UdpSocket::local_addr` gives
  the port. A range with no free port is `AddrInUse`.

## Listeners

* A listener keeps one free listen socket. The reactor takes the inbound
  packets one at a time (`Interface::poll_ingress_single`) and reads the
  head of each in the queue: before a SYN goes to smoltcp, the listener of
  its port gets a free listen socket. Thus a burst of SYNs to one port gets
  no RST (`a_burst_of_connects_to_one_port_gets_no_reset`: 48 at once).
* The bound is `max_connections`: the open and the half-open connections
  of the stack. A SYN past it waits: the stack drops it, counts it in
  `dropped`, and the peer sends it again (`a_syn_past_the_connection_limit_waits`).
* The queue of a listener holds 64 accepted streams. When it is full, an
  established connection waits in the listener, and the next `accept`
  takes it (`a_burst_past_the_accept_queue_loses_no_connection`: 100).
* A SYN sent again (its SYN-ACK was lost) whose 4-tuple a socket holds does
  not reach a listen socket: smoltcp gives a segment to the first socket of
  its set that takes it, and a newer listen socket in an earlier slot would
  take it (`a_syn_sent_again_reaches_its_own_socket`).

## Close

* `TcpStream::close` and a drop are one graceful close, with no wait in
  the caller: the stack sends each queued byte (in the channel from the
  app and in the socket), then the FIN, and frees the socket at the end.
  The bytes that come in after it are discarded
  (`a_dropped_stream_sends_each_queued_byte_then_the_end`: 16 MiB).
* The bound: a dropped stream that makes no progress (no change of its TCP
  state, of its send queue and of its queued bytes) for
  `StackConfig::linger` is aborted (a RST), and its socket is freed: a dead
  peer, a peer in FIN-WAIT-2 that never sends its FIN, or a peer that reads
  nothing for that time (`a_dropped_stream_to_a_dead_peer_is_freed_after_the_linger`,
  `a_dropped_stream_whose_peer_never_closes_is_freed_after_the_linger`).
* `TcpListener::close` and a drop free the listen sockets, the port and the
  address that the listener made the stack own (when no listener, no
  connection and no RST that waits for room uses it; T-4578). The streams that it accepted stay. The streams in
  its queue and its established connections close as dropped streams do;
  its half-open sockets go (`dropped_listeners_free_their_sockets_and_their_ports`:
  1,000 ports one after the other).
* `abort` sends a RST: the socket leaves the set after smoltcp sent it
  (`an_abort_sends_a_reset`).
* `reset_when_sent` ends a stream that was cut: the peer gets each byte that was
  written, then a RST, and no FIN
  (`each_byte_arrives_and_then_a_reset`; the plants
  `netstack-reset-does-not-wait-for-the-bytes` and
  `netstack-reset-comes-after-a-fin`; T-4594). It does not wait, and the stream
  can be dropped at once. `StreamReset`, from `reset_handle()`, makes the same
  call for a stream that a box or a copy holds. Call it before the drop.
  * Nothing waits: the RST goes at once. So it does after our own FIN. After
    the FIN of both sides, no RST goes.
  * A write after it is `BrokenPipe`. One that began in another task before it
    goes before the RST
    (`a_write_that_began_before_the_call_goes_before_the_reset`; the plant
    `netstack-reset-cuts-a-write-that-began`). The bytes that come in after it are
    discarded, so that a peer that sends before it reads goes on. A read gives
    the bytes that the stack gave before, then `ConnectionReset`.
  * The wait ends as that of a dropped stream: a peer with no progress for
    `linger`, or with no answer for `tcp_timeout`, gets the RST with bytes
    missing. This holds for a stream that the app keeps too. `reset_all`, the
    stop of the stack and an `abort` also end it.
  * `closed()`, called before the drop, tells the result: `Done` when the peer
    acknowledged each byte, else `Reset` or `TimedOut`. After an `abort` it is
    `Done`.
  * The connection keeps its two buffers and its place in `max_connections`
    until its end. A second call and a drop change nothing.
  * The TCP of the peer acknowledges, not its program. A system can discard
    what its program did not read when the RST comes. TCP sends a lost RST no
    second time: the next packet of the peer brings another one
    (`a_lost_reset_comes_again_at_the_next_packet_of_the_peer`).
* An abort, a close and a change of Nagle need no place in a queue, so none gets
  lost (`an_abort_and_a_close_behind_many_asks_are_not_lost`; the plant
  `netstack-ask-behind-another-is-lost`; T-4574).
* Bytes that the app did not read hold no end (T-4577). The FIN of a shutdown
  goes, and the app reads each byte after it, then the end
  (`unread_bytes_do_not_hold_the_fin_and_are_not_lost`). A write after a reset
  or a timeout fails at once (`a_write_after_a_reset_fails_with_unread_bytes`),
  and so does a write after the own shutdown, with `BrokenPipe`
  (`a_write_after_the_own_shutdown_fails`).
* The TCP timeout (`StackConfig::tcp_timeout`): a connect with no answer,
  and a stream whose peer gives no answer to its data or its keepalive,
  end with `TimedOut` after the timeout; smoltcp sends a RST, and the stack
  frees the socket. The reactor reads the head of each inbound RST: a RST
  of the peer that closed the socket stays `ConnectionReset` (or
  `ConnectionRefused` before the handshake), and a close with no RST and no
  abort is the timeout. With the keepalive, an idle stream to a live peer
  stays (`a_connect_with_no_answer_ends_at_the_timeout`,
  `a_stream_whose_peer_is_gone_ends_at_the_timeout`,
  `an_idle_stream_to_a_live_peer_outlives_the_timeout`,
  `a_reset_of_the_peer_is_no_timeout`).
* `TcpStream::closed()` tells how a connection ended: `Closed::Reset`,
  `Closed::TimedOut` or `Closed::Done`. A relay needs it after the FIN of the
  peer: its copy reads no more, has nothing to write, and sees no reset and no
  timeout. The future borrows nothing, so it stands in a `select!` beside
  `copy_bidirectional`. Each call gives a new one, also after the end, and each
  one ends. It tells the end of the connection, not of its bytes: after `Done`,
  let the copy go on to its end. Our own drop, close and abort (with no
  `reset_when_sent` before them) are `Done` at once (`an_end_after_the_end_of_the_read_side_ends_a_relay`,
  `a_clean_end_is_done_also_for_a_later_call`, `an_end_of_our_own_is_done`,
  `each_other_end_is_told`; the plant `netstack-end-is-not-told`; T-4559).
* `NetStack::reset_all(reason)` (and `StackReset::reset`, a handle that a
  task keeps) ends each open stream and each UDP socket at once: the link
  is dead, or the consumer closes it. Each RST goes out when the link takes
  it; the stack does not wait for it and frees each socket. The app reads
  the bytes that it had, then `ConnectionReset` with `reason`; a write that
  waits, a UDP receive and a UDP send fail the same way. A listener stays,
  and a socket after the reset works
  (`a_reset_fails_each_stream_and_each_udp_socket`,
  `a_write_that_waits_fails_at_a_reset`).
* The stop of the reactor (a shutdown, the drop of the stack, a panic)
  ends each open socket the same way, with its cause: "the stack is shut
  down", or a panic. `stop_reason` and `stopped()` give the cause, and a
  new command fails with it (`a_shutdown_fails_each_socket_with_its_cause`,
  `a_panic_of_the_reactor_fails_each_socket`). An accept gives the cause too.
  The queues of the link stay: a pump that waits on `link_out` selects on
  `stopped()`.

## The net under the reactor

A panic in smoltcp ends one socket, and not the stack (T-4566). The stack
catches a panic at each of three places: the work on one inbound packet, one
poll of the outbound packets, and the look at the timers.

**It needs unwinding.** In a program with `panic = "abort"` there is no net: a
panic ends the process, as before. Such a program has the repairs of smoltcp
alone.

| What a panic can leave half changed | What the stack does with it |
| --- | --- |
| The packet | It is gone. |
| The TCP socket that smoltcp worked on (`Interface::socket_at_work`) | It leaves the stack. Its app reads the bytes that it has, then `ConnectionReset` with "a fault in the stack ended the connection". Its peer gets a RST. The bytes that wait in the socket are lost. A listener gets a new listen socket. |
| The UDP socket that smoltcp worked on | It loses the datagrams in smoltcp, and binds its port again. |
| The interface: its fragments, the assembler of packets, its random numbers | A new interface with the same addresses takes its place. |

The other sockets, the queues and the state of the reactor take no part in the
call that panicked.

* `NetStats::panics` counts each caught panic. The log (`tracing`, level error)
  tells the first 16 of a minute: the place, the protocol, the size of the
  packet and the kind of the socket, and never the bytes. A count over 0 is a
  fault of the stack: report it.
* The net has two bounds in a minute. After 1000 panics, the stack stops. After
  16 panics for which neither a packet nor a TCP socket went away, it stops too:
  nothing would end the next one. The stop is the stop of a panic with no net:
  each wait ends, and `stop_reason` names it
  (`a_net_that_does_not_hold_ends_the_stack_and_nobody_waits`).
* A panic in the code of the reactor, or in a hook of the consumer (`Admit`,
  `GatewayService`), is not in the net: it stops the stack
  (`a_panic_outside_the_net_ends_the_stack_and_nobody_waits`).
* A panic hook runs before the unwinding. A hook that ends the process asks
  `panic_is_caught()` first (`a_panic_hook_can_ask_the_net`):

```rust
std::panic::set_hook(Box::new(|panic| {
    eprintln!("{panic}");
    if !pod_netstack::panic_is_caught() { std::process::abort() }
}));
```

The tests plant a panic by a packet that ends with a mark
(`crates/pod-netstack/src/stack/tests/net.rs`). The plants are
`netstack-net-catches-nothing`, `netstack-net-keeps-the-socket` and
`netstack-broken-socket-gives-its-memory-back`.

## The passes of the reactor

One pass takes the packets that came in, serves the sockets, and sends. Nothing
that can go now waits for the tick (`StackConfig::max_poll_interval`; T-4577):

* The send after the service takes no packet in: the next pass has it at once
  (`a_packet_during_the_service_does_not_wait_for_the_tick`).
* A pass takes at most 512 packets, as many as the outbound queue of a link
  holds. Then it serves the sockets, and the other tasks have a turn, so a link
  that is faster than the stack does not hold them
  (`a_pass_takes_a_bound_of_packets`).
* A datagram that found the send buffer full goes in the next pass, which comes
  at once when the link has room
  (`a_burst_of_large_datagrams_does_not_wait_for_the_tick`).
* A full channel to an app leaves a mark, and the next read of the app kicks the
  reactor for it. `stack/mark.rs` is the one place with the order of the two
  (`a_mark_and_the_room_do_not_miss_each_other`, also with Miri, whose threads
  have weak memory as ARM has it).

## A full link

The outbound queue of a link holds 512 packets. While it is full, each packet
stays in its socket, and none is lost (T-4568, T-4572):

* Each time limit runs. At the limit, the app gets the end at once, and the
  connection is gone for it. The socket stays until its RST found room, and it
  counts in `max_connections` until then (`a_full_link_stops_no_time_limit`; the
  plants `netstack-full-link-stops-the-timers` and
  `netstack-end-waits-for-a-full-link`).
* The stack waits. It looks at its time limits each 100 ms, and it goes on at
  once when a quarter of the queue is free
  (`a_full_link_makes_no_loop_and_room_wakes_the_stack`; the plant
  `netstack-full-link-makes-a-loop`).
* The sockets take the room in turn: a pass starts at the first socket that found
  none in the pass before (`the_sockets_take_the_room_in_turn`; the plant
  `netstack-first-socket-takes-the-link`).
* The answer to an inbound packet (an ACK of a segment out of order, a RST for a
  closed port) waits in no socket: the full queue drops it, and
  `DeviceStats::tx_dropped` counts it.

## Any IP

A router answers for each destination of a program (podnet's netns
router, PodUtils/podnet#454; T-222):

* `StackConfig::any_ip` takes each packet, to each address. With it off
  (the default), a packet to an address that the stack does not own is
  dropped, as before.
* `listen_any(port)` listens on each address of both families. The
  `local_addr` of each accepted stream is the destination of its SYN: the
  address that the program dialed.
* `bind_udp_any(port)` binds on each address. `recv_from_to` gives the
  destination of each datagram, and `send_to_from(buf, remote, source)`
  answers from it. The source port is the port of the socket.
* A socket on each address and a socket on one address do not share a
  port (`AddrInUse`, both ways): smoltcp gives a packet to the first socket
  of its set that takes it, so the two would race. The gateway service is
  the first socket of the set for the life of the stack: it keeps its
  address, and a UDP socket on each address of its port takes the other
  destinations. A UDP bind at the address and the port of the service is
  `AddrInUse` (that socket would get no datagram).
* A listener on one address that the stack does not own makes the stack
  own it, also with any IP: smoltcp 0.14's `has_ip_addr` is true for each
  address with any IP, so the stack reads the list of the interface.
* `StackConfig::checksum` (`LinkDevice::with_checksum`): the end of a veth
  pair with its offload on sends partial TCP and UDP sums. podnet's veth
  wire sets `Checksum::Tx` for `ipv4`, `tcp`, `udp` and `icmpv4`: the
  stack computes each sum and verifies none.

## The fork of smoltcp

- **Upstream**: the crate `smoltcp` 0.14.0 as crates.io publishes it
  (smoltcp-rs/smoltcp, 0BSD).
- **The tree**: `vendor/smoltcp` is that crate byte for byte, with the patches
  of `vendor/patches/smoltcp/` applied in order. `scripts/check-vendor.py` (CI)
  compares the two.
- **0001-package.patch**: the package is `pod-smoltcp`, so a consumer of
  `pod-netstack` gets it through the git tag with no `[patch]`. Its library
  keeps the name `smoltcp`, and `pod_netstack::smoltcp` re-exports it. It has
  the features that the workspace uses, and no other. A test build of it is
  empty: its unit tests need dev-dependencies that the fork does not have. It
  asks for `heapless` 0.9.4: the versions before it have RUSTSEC-2026-0574 to
  RUSTSEC-2026-0578, and smoltcp reaches none of them.
- **0002-window-of-a-syn.patch** (T-4563): the window of a SYN and of a SYN-ACK
  has no scale. smoltcp checked a segment against that window with the scale of
  the receive buffer, took data behind the buffer, and panicked when the stream
  came to it.
- **0003-no-window-told.patch** (T-4564): a SYN of the peer can come before the
  own SYN left. No window is told then, and smoltcp subtracted the next number
  from it.
- **0004-listen-again.patch** (T-4565): a socket that a RST sends back to
  LISTEN kept the window, the scale and more of the last peer.
- **0005-window-end-before-its-start.patch** (T-4565): a FIN at the last byte
  of the window puts the next number one past it. Half the sequence space away,
  each number is before the other, so the check took such a segment.
- **0006-socket-at-work.patch**: `Interface::socket_at_work` names the socket
  that a pass works on, so that a panic in the pass tells which socket to throw
  away. Read it only after a panic: a pass clears it at its start alone.
- **0007-fast-retransmit-with-no-room.patch** (T-4572): a device with no room
  lost the segment that three ACKs asked for.
- **0008-egress-goes-on.patch** (T-4568): the egress stopped at the first
  socket that found no room, always from the first slot. It goes on now with no
  second ask of the device, and the next pass starts at that socket.
- **0009-owned-ring-storage.patch** (T-4560): `RingBuffer::with_owner` takes
  memory that the buffer owns. Without it, a buffer in memory of another kind
  needs a slice with a static lifetime, and each move of a socket to another
  set, as the net under the reactor makes it, must keep the memory by hand.
- **0010-first-sequence-numbers.patch** (T-4567): the first sequence number of
  a connection is a clock plus a keyed hash of its two ends (RFC 6528,
  SipHash-2-4), with the key `Config::sequence_key` of each interface. smoltcp
  took it from a small generator whose next numbers follow from the last ones.
  The hash is the crate `siphasher`, whose own tests have the 64 vectors of
  the paper.
- **0011-time-wait-keeps-unread-bytes.patch** (T-4582): 10 s after the last FIN
  smoltcp resets a socket in TIME-WAIT, and the reset drops the receive buffer.
  An app that did not read for so long lost these bytes and read a clean end. The
  socket now waits until its receive buffer is empty.
- **0012-fin-received.patch** (T-4585): `Socket::fin_received` says that the peer
  ended its side, also after a RST. The stack then gives the reader an end and no
  error.
- **The tests**: `stack/tests/{hostile,presyn,storm,across}.rs`, `tests/tail.rs` and
  `tests/hostile_fuzz.rs`. Do the long runs (`--ignored`) at each change of the
  fork.
- **To carry it to another version**: do the steps of "The fork of h2"
  (`crates/pod-ws/README.md`) with `smoltcp`. Remove a patch only when a
  release of smoltcp passes its test.

## smoltcp 0.14

The crate moves podnet's stack from smoltcp `=0.12.0` to 0.14, with
podnet's features (`std`, `medium-ip`, `proto-ipv4`, `proto-ipv6`,
`socket-tcp`, `socket-udp`, `socket-tcp-reno`, `socket-tcp-cubic`,
`assembler-max-segment-count-32`). The API that the stack uses is the same
in 0.14; no code changed for it. What the consumers rely on, and the test
of each:

* The medium `ip` for each stack: each test.
* The close of a socket after its send and receive queues are empty, and
  `TimeWait` read as closed: `closed_connections_leave_no_socket` (20
  connections whose server drops its handle with its reply queued; each
  socket leaves the set).
* The buffers of 64 KiB of `StackConfig::default`, and a large download at
  full speed with a bounded link: `a_large_download_crosses_a_bounded_link`
  (16 MiB between two stacks over the queues of `LinkDevice::link`; about
  1 s in a debug build). In podnet, the netns backend moved 48 MiB in 2 s
  (`netns_backend_moves_a_large_download`) and the tunnel device filled a
  window of 512 KiB at 40 ms (`tests/tcp_window.rs`, 11 MB/s).
* The stack sets no congestion controller (`CongestionControl::None`) by
  default, as podnet did; `StackConfig::congestion_control` sets Reno or
  CUBIC (`a_download_with_each_controller_crosses_a_bounded_link`). The
  next section gives the rate of each controller.

## The congestion controllers

In slow start, Reno and CUBIC of smoltcp 0.14 add one segment to the
window for each ACK (RFC 5681; 0.12 added each acknowledged byte). A
receiver of smoltcp sends its ACK in the pass of egress: `Interface::poll`
takes each waiting packet first, so one poll gives one ACK for all the
segments that it takes. The rate thus depends on the link:

* A link that delivers each burst at one time (podnet's
  `tests/tcp_window.rs`): one ACK for each round trip, so the window grows
  by one segment for each round trip. Reno and CUBIC stay slow.
* A link that delivers the packets one by one (a serial link): one ACK
  for each two segments (the delayed ACK of smoltcp), so the window grows
  by half for each round trip. After the slow start, the rate is that of
  no controller.

`link_rate` (T-188) measures it: a download of 8 MiB between two
interfaces of smoltcp over `LinkDevice::link`, 20 ms in each direction,
buffers of 512 KiB, on a virtual clock. The burst link has the window as
its limit (512 KiB in 40 ms); the serial link has 100 Mbit/s. In MB/s
(`cargo test -p pod-netstack --lib link_rate -- --nocapture`):

| Link | Limit | None | Reno | CUBIC |
| --- | --- | --- | --- | --- |
| Burst | 13.11 | 11.34 | 1.80 | 1.80 |
| Burst, the second half | 13.11 | 10.20 | 2.98 | 2.98 |
| Serial | 12.50 | 11.00 | 6.72 | 6.72 |
| Serial, the second half | 12.50 | 10.58 | 10.58 | 10.58 |
| Serial, receiver with no ACK delay | 12.50 | | 7.90 | 7.90 |

A change of the receiver is the fix that a consumer can use (Reno, burst
link):

| Receiver | MB/s | ACKs |
| --- | --- | --- |
| `Interface::poll`, ACK delay 10 ms (the default) | 1.80 | 118 |
| `Interface::poll`, `set_ack_delay(None)` | 1.80 | 119 |
| `poll_ingress_single` and `poll_egress` after each packet | 6.36 | 3,388 |
| The same, `set_ack_delay(None)` | 8.22 | 6,818 |

No segment is sent again in a case: the server sends 6,769 packets
(6,766 segments of data). The reactor of `NetStack` takes each waiting
packet with `Interface::poll_ingress_single`, then runs one pass of egress,
as `Interface::poll` does; T-197 has its ACKs.

## Parity

With podnet `crates/podnet-vnet` at `f7ed86b` (the files are the same at
`da6705f`):

* Each item of the cut is here, with its behaviour: the reactor and its
  poll loop (`max_poll_interval`, the kick of a write, the waker of the
  inbound queue), the listeners, the owned address of a
  listener off the stack's own address, the connect with its family, the
  deferred close of a dropped stream, `TimeWait` as closed, the removal of
  each closed socket and its count, UDP, `VnetDatagrams` (as
  `UdpDatagrams`), the link device with its bounds, its hold when full,
  its local addresses and its counters, the record device.
* Changes:
  * The endpoints are `std::net::SocketAddr` (podnet: `VirtAddr`, with the
    abstract names of its shim); a call takes `impl Into<SocketAddr>`, so
    podnet's `VirtAddr` goes in as it is. The subnet is `Subnet` (podnet's
    `VirtualSubnet` without the allocation and the names).
  * The field `acl` is `admit` (a trait), `dns` is `gateway_service` (a
    trait with its port), and the recorder is a `PacketTap`.
  * The stack takes no bytes from a TCP socket while the channel to the
    app is full, and the next read of the app kicks the reactor. podnet
    took the bytes first and dropped them when the channel (64 chunks) was
    full: a reader slower than the link got a stream with a hole
    (`a_slow_reader_gets_each_byte_and_the_end`; the plant
    `netstack-receive-with-no-room`). The end of the stream and the
    handshake are sent again at the next pass when the channel was full.
  * A listen or a connect that smoltcp refuses removes the socket that
    it added to the set (`a_refused_bind_frees_its_socket`).
  * A UDP bind of port 0 takes a free port (T-589). podnet's `bind_udp`
    refused port 0.
  * UDP (T-257 to T-259; the section "UDP"): podnet's reactor took a
    datagram from smoltcp with no room in the channel to the app and lost
    it, counted no lost datagram, sent a datagram over the MTU with `Ok`
    and lost it, lost a datagram that a full send buffer did not take, and
    kept the socket and the port of a dropped UDP socket.
  * A UDP send to an address of the other family than the source is
    `InvalidInput` (`UdpSocket` and `UdpDatagrams`), and the reactor drops
    such a datagram: podnet's reactor gave it to smoltcp, which panicked on
    a packet of two families, and the stack stopped
    (`a_datagram_to_the_other_family_is_refused_and_the_stack_runs`).
  * A poisoned lock of a packet queue does not panic.
  * The close of a stream and of a listener, and the listen sockets of a
    listener (T-230, T-231, T-232; the sections "Listeners" and "Close"):
    podnet's listener kept `accept_pool` listen sockets and answered a SYN
    past them with a RST; a dropped listener kept its sockets and its port;
    a dropped stream closed its socket at once and lost the bytes in the
    channel from the app; an abort sent no RST; a RST of the peer read as a
    clean end.
  * The messages of the errors name the policy and the subnet, not the ACL
    and the virtual subnet.
  * `LinkDevice::with_stats` after `LinkDevice::link` moves the count of
    the drops of the inbound queue to the new counters; the queue counted
    them in the counters that the device had before
    (`shared_counters_take_the_inbound_drops_of_each_link`; the plant
    `netstack-shared-counters-lose-the-drops`, T-335).
  * The congestion controller, the burst limit and the shared counters of
    podnet's WARP stack (`src/warp/ip.rs`) are settings of each stack
    (`congestion_control`, `max_burst`, `link_stats`; T-335, the section
    "Settings").
* Not here (stays in podnet): the abstract names of the shim (`addr.rs`),
  the ACL, the resolver, the recorder and its pcap, the switch and its
  framing, the proxy, the shim, the control protocol, the dialers, the
  door, the proof of `net doctor` (`stack/proof.rs`), wg-quick and the
  Tailscale SSH shims.

## Adoption map

### podnet

The rows of podnet (tag `v0.20.0`, PodUtils/podnet#445; the `taken`
lines of `SOURCES`):

| Old (`crates/podnet-vnet/src/`) | New |
| --- | --- |
| `stack.rs`: `Clock`, `StackConfig`, `StackEvent`, `NetStats`, `NetStatsSnapshot`, `NetStack` | `pod_netstack::stack::*`, given by `stack.rs` at its old path |
| `stack/reactor.rs`, `stack/service.rs` | gone (the reactor of `pod_netstack::stack`) |
| `stack/socket.rs`: `TcpStream`, `TcpListener`, `UdpSocket`, `SocketCount` | `pod_netstack::stack::{..}` |
| `stack/datagrams.rs`: `VnetDatagrams` | `pod_netstack::UdpDatagrams`, re-exported as `VnetDatagrams` |
| `stack.rs`: `net::LOCAL_IP`, the module `proof` | stay in `stack.rs` |
| `StackConfig::acl: Option<Arc<Acl>>` | `StackConfig::admit: Option<Arc<dyn Admit>>`; `impl Admit for Acl` (`policy.rs`) |
| `StackConfig::dns: Option<Arc<Resolver>>` | `StackConfig::gateway_service: Option<Arc<dyn GatewayService>>`; `impl GatewayService for Resolver` (`dns.rs`, port 53) |
| `StackConfig::subnet: VirtualSubnet` | `pod_netstack::Subnet`; `From` both ways in `addr.rs` (`Resolver::from_maps(.., &config.subnet.into())`) |
| `TcpStream::local_addr`, `peer_addr`, `UdpSocket::recv_from`, the events: `VirtAddr` | `SocketAddr` (`VirtAddr::from(..)` where podnet needs it; the dialer takes it as it is) |
| `device.rs`: `DeviceStats`, `DeviceStatsSnapshot`, `PacketQueue`, `LinkDevice`, `LinkRx`, `LinkTx`, `LINK_OUTBOUND`, `LINK_INBOUND` | `pod_netstack::device::*`, given by `device.rs` |
| `device.rs`: `TunnelDevice` | stays, an alias of `LinkDevice` |
| `device.rs`: `RecordingDevice<D>`, `RecordRx`, `RecordTx` | `pod_netstack::device::RecordingDevice<D, Recorder>` (the alias `RecordingDevice<D>`); `impl PacketTap for Recorder` (`record.rs`) |
| `lib.rs`: the build check of `IFACE_MAX_ADDR_COUNT` | in `pod-netstack` |
| tests `clock_is_monotonic`, `udp_loopback_round_trip`, `a_listener_on_another_address_accepts`, `outside_subnet_is_refused`, `tcp_nodelay_is_recorded`, `application_writes_wake_the_reactor`, `ipv6_loopback_round_trip` (`stack/tests.rs`); the nine tests of `device.rs` | here, with the same names |
| tests `virtual_dns_answers_at_the_gateway`, `acl_refuses_connections` | here with stand-ins; they stay in podnet too, over its `Resolver` and `Acl` |
| tests `proof_completes`, `async_loopback_round_trip` | stay in podnet (the proof); `async_loopback_round_trip` is here too, with no proof |
| `smoltcp = "=0.12.0"` (root, `podnet-netns`, `podnet-vnet`) | `smoltcp = "0.14"`, one version in the tree; `futures` leaves `podnet-vnet` |
| `tests/tcp_window.rs` | its sockets set `CongestionControl::None`, as podnet's stacks (T-188) |
| `src/warp/ip.rs`: `set_cc` and `cc`, `tcp_burst` (`LinkDevice::with_max_burst`), `LINK_STATS` (`LinkDevice::with_stats`) | `StackConfig::congestion_control`, `max_burst`, `link_stats`; `pod_warp::NetSettings` sets them (T-335) |
| `src/warp/ip.rs`: `TCP_TIMEOUT`, `TCP_KEEPALIVE`, `set_nagle_enabled(false)` of `Driver::tcp_socket`; tests `a_tcp_socket_has_a_timeout_and_a_keepalive`, `the_tcp_sockets_have_no_nagle` | `StackConfig::tcp_timeout`, `tcp_keepalive`, `nodelay`; `pod_warp::NetSettings` sets them (T-393); the two tests here, with the same names (`stack/tests/timeout.rs`) |
| `.cargo/config.toml`: `SMOLTCP_IFACE_MAX_ADDR_COUNT = "8"` | stays: each binary that links `pod-netstack` needs it |
| the record (`TODO/`): the citations of the removed files | `PodUtils/podcrates:crates/pod-netstack/src/..` |
| each `pod-*` dependency | tag `v0.20.0`; `podnet-vnet` adds `pod-netstack` |

### Later consumers

* `pod-warp` (podnet `src/warp/ip.rs`, PodUtils/podnet#427): the TCP and UDP
  of WARP over the link device; it drives smoltcp 0.14 with it now.
* podnet's netns router (`crates/podnet-netns/src/netns/backend.rs`,
  `udpflow.rs`): PodUtils/podnet@T-249 moved it onto the stack with the
  calls of "Any IP" (T-222) at podnet `a7350b2`; its hold of a SYN is
  `pod_hold::syn_hold` on this stack (T-170, step 2).
* `pod-netlab` (PodUtils/podvm#178): the network labs of podvm.

## Tests

`cargo test -p pod-netstack`, also with `--all-features`: the stack (TCP and UDP on the loopback, IPv6,
a listener off the stack's address, a refused connect, the wake of a
write, the hooks, the close of each socket, a slow reader, a large
download over two bounded links, the refused binds, a UDP send of two
families), the close of a listener (`listener.rs`) and of a stream
(`close.rs`: the queued bytes, also after the peer closed first, the
linger, the abort and its RST on the link, a reset after a full channel),
the reset after the bytes and each edge of its wait (`sent.rs`),
the hold of a full link (`hold.rs`: each packet that the stack holds while
the outbound queue is full goes when it drains, and none is dropped), the
end of each socket by the stack
(`reset.rs`: a reset of the consumer, a write that waits, a shutdown, a
panic of the reactor), the TCP timeout, the keepalive and no Nagle
(`timeout.rs`: the settings of a socket, a connect and a stream to a peer
that is gone, an idle stream to a live peer, a reset of the peer), a burst of SYNs (`burst.rs`: 48 at
once, a full accept queue, `max_connections`, a SYN sent again; no RST on
the link), UDP over a link (`udp.rs`: a burst with no reader, the counters,
the size of a datagram for each build, the fragments, the drop of a
socket), a UDP bind of port 0 (`ephemeral.rs`: two free ports, on one
address and on each address, a held port skipped; one port tells no other), any IP between a router and a
program over a link (`any.rs`:
TCP and UDP to each destination, any IP off, a listener off the router's
address, the ports that a socket on each address shares), the checksums
(`checksum.rs`: a partial sum with `Checksum::Tx` and with the default),
the device (the loopback, the tunnel, the bounds, the hold, the waker, the
tap, the checksums), the subnet, and the rate of each congestion
controller over a delay link (`link_rate`, on a virtual clock). The plant
`netstack-receive-with-no-room` (`scripts/plants/`) proves the test of the
slow reader; the plant `netstack-link-rate-no-controller` proves the tests
of the rate; the plants `netstack-any-ip-not-set` and
`netstack-listener-owns-by-has-ip-addr` prove the tests of any IP. The
plants `netstack-dropped-listener-stays`,
`netstack-dropped-stream-closes-at-once`,
`netstack-dropped-stream-never-lingers`, `netstack-reset-with-no-room`,
`netstack-syn-finds-no-listen-socket`,
`netstack-syn-again-to-a-listen-socket` and
`netstack-close-wait-closes-at-once` prove the tests of the close and of
the listeners; `netstack-link-drops-at-a-full-queue` proves the test of
`hold.rs`; `netstack-abort-frees-the-socket-at-once` proves the test
of the RST on the link. The plants `netstack-udp-backlog-lost-at-a-full-channel`,
`netstack-udp-backlog-waits-for-the-tick`, `netstack-udp-loss-not-counted`,
`netstack-udp-send-loss-not-counted`, `netstack-udp-over-the-limit-goes` and
`netstack-dropped-udp-socket-stays` prove the tests of UDP;
`netstack-udp-port-zero-refused`,
`netstack-udp-port-zero-takes-a-held-port` and
`netstack-port-tells-another-one` prove the tests of `ephemeral.rs`. The plants
`netstack-reset-wakes-no-write` and `netstack-stop-reads-a-clean-end`
prove the tests of `reset.rs`. The plants `netstack-tcp-timeout-not-set`
and `netstack-peer-reset-read-as-timeout` prove the tests of
`timeout.rs`. The plants `netstack-packet-behind-the-service-waits`,
`netstack-datagrams-wait-for-the-tick` and `netstack-pass-has-no-bound` prove
the tests of `passes.rs`; `netstack-mark-has-no-fence` proves the test of
`marks.rs`; `netstack-write-after-a-reset-waits`,
`netstack-write-after-the-shutdown-is-taken` and
`netstack-fin-waits-for-the-reader` prove the tests of `ends.rs`;
`netstack-address-of-a-reset-goes-first` proves the test of the address in
`no_room.rs`.

## Sources

`SOURCES` lists each imported file with its blob.
