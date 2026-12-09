# The changes of the schemas

One row for each change of a schema of `schemas/`. A reader that pins a
schema by its SHA-256 finds here the hash of each tag and each added
field. `scripts/check-schemas.py` (CI) checks the rows against the files.

* **Tag**: the first tag that holds the change, or `next` when no tag holds
  it yet. The release sets `next` to its tag (`docs/maintenance.md`, "A
  release").
* **Schema**: `NAME.vN`, the file `schemas/NAME.vN.schema.json`.
* **Field**: the dotted path of the field; a branch of a tagged union is a
  part of the path (`hello.host`); `*` is the whole schema.
* **Change**: `new` (a new schema id), `added` (an optional field, or a
  value of a field), `text` (no change of a field: words, the generator),
  `changed`, `removed`, `required` (the changes that need a new schema
  id), `withdrawn` (the file is removed).
* **SHA-256**: of the file at the tag; for `next`, of the file now.

The rules (the ruling "Schema ids", `crates/pod-job/README.md`, "Versions
of a record"):

1. A change of a schema file comes with a row in the same commit. The rows
   of one schema and one tag have one hash, the hash of the file at that
   tag.
2. A changed type, unit or meaning of a field, a removed field and a new
   required field get a new schema id (`NAME.v2`), with a row `new`, and a
   COORD issue `(to all)`. The old id keeps its file.
3. An added optional field keeps the id, with a row `added`. The hand-off
   COORD issue of its tag names it.

A row of a tag before the ruling "Schema ids" (v0.18.0) can show a change
that kept its id.

| Tag | Schema | Field | Change | What | SHA-256 |
| --- | --- | --- | --- | --- | --- |
| v0.8.0 | `broker-policy.v1` | `*` | new | The policy of a job of the egress broker, with the field `version` (T-099). | bdbcae9d106c9080fdaab5a7502aad74cadf26530e1cb75960306ecd2d294139 |
| v0.8.0 | `log.v1` | `*` | new | One JSON log line of a tool (T-101). | 051c577f927b43804bfd6d3d7ae084acad9617c98d74e96414adce96084a5f19 |
| v0.17.0 | `job-offer.v1` | `*` | new | The job offer of a source (T-163, from podrunner). | 97b61be8ae9ba292d87ada330eabdbe93a1472a0f91398d8255aec83a0b8fcd5 |
| v0.17.0 | `run-report-public.v1` | `*` | new | The end of one job for a source that is not `operator_controlled` (T-163). | df77c2139e34598a314a44e5a9fe54bd33f9c5cc93a388d9cf354234609edbdd |
| v0.17.0 | `run-report.v1` | `*` | new | The end of one job for the operator (T-163). | e2b6f139e0de843cdb1986f5d521058b6ca78736d8bf6f0382c29a8b35841898 |
| v0.17.0 | `unit-capability.v1` | `*` | new | What one unit kind of one host gives (T-163). | e6baab91c340569a6607e1a84f0c3cf9e63681c20078dda6f377055d1a87ad50 |
| v0.18.0 | `broker-policy.v1` | `version` | removed | The version is the field `schema` (T-177). | 2f5949c063c3021372857005a241fce0e970aea762c91393f606d0cba783fcf2 |
| v0.18.0 | `broker-policy.v1` | `schema` | required | The constant 1, the first key (T-177). | 2f5949c063c3021372857005a241fce0e970aea762c91393f606d0cba783fcf2 |
| v0.18.0 | `job-offer.v1` | `policy` | changed | An empty object or a policy of `broker-policy.v1` (T-178). | 9433afeb8856be61491927a28bb43d6554dc7484458e0395b3ca39a7cde146f5 |
| v0.18.0 | `log.v1` | `schema` | required | The constant 1, the first key (T-177). | d1b4b66317abbe13f21263dc1debe579375e80c73cd68f0d65a2c68d387f8502 |
| v0.26.0 | `run-report-public.v1` | `exit_reason` | added | The value `limit` (T-226). | 573f6cff7fa88594b75fb913abd578fc4b4cc21f768a34851a7feebace02487d |
| v0.26.0 | `run-report.v1` | `claim_to_first_step_s` | added | Seconds from the claim to the first step; private (T-226). | 05e4ab5895a08b8135c45ab5bb58d8087261e485836ada43b788ae0b95d90ba6 |
| v0.26.0 | `run-report.v1` | `job_images` | added | The digests of the images of the job; private (T-226). | 05e4ab5895a08b8135c45ab5bb58d8087261e485836ada43b788ae0b95d90ba6 |
| v0.26.0 | `run-report.v1` | `exit_reason` | added | The value `limit` (T-226). | 05e4ab5895a08b8135c45ab5bb58d8087261e485836ada43b788ae0b95d90ba6 |
| v0.38.0 | `job-offer.v1` | `trust_inputs.actor_class` | added | The values `agent` and `bot` (T-505). | 0ded4a8bc72b0adde6cc5bf089792bc86062a96236af32363b9741b13e0468d1 |
| v0.40.0 | `run-report-public.v1` | `cpu_s` | added | The CPU time of the unit: a count or `unknown` (T-527). | 7938d9ed348e7b136c53621c5309221746c5e7a80228ce0d503ec245182a4eea |
| v0.40.0 | `run-report-public.v1` | `peak_rss_mib` | added | The peak memory of the unit: a count or `unknown` (T-527). | 7938d9ed348e7b136c53621c5309221746c5e7a80228ce0d503ec245182a4eea |
| v0.40.0 | `run-report.v1` | `cpu_s` | added | The CPU time of the unit: a count or `unknown` (T-527). | 5f01a96a0ac2b6b373824b98b4031bd67ac0b602cdb01c5e5edfe4ece4e9ce3d |
| v0.40.0 | `run-report.v1` | `peak_rss_mib` | added | The peak memory of the unit: a count or `unknown` (T-527). | 5f01a96a0ac2b6b373824b98b4031bd67ac0b602cdb01c5e5edfe4ece4e9ce3d |
| v0.42.0 | `hostprobe-report.v1` | `*` | new | The report of pod-hostprobe (T-107). | 6044f5bfd753d2994430a34545434b8ecf2436080182f855a2e98e91538e60ea |
| v0.42.0 | `job-offer.v1` | `unit_need.container_engine` | added | The job needs a container engine inside the unit (T-553). | bde159f4eb118c0f1c71cf2dead47a08fa76df0d662236b58088918d154e46b4 |
| v0.42.0 | `unit-capability.v1` | `container` | added | The value `engine` (T-553). | fa28669044f4c85ac56e08b4fe8d51b5a552e29b8aa8df4c7a05a2ed31b95a8b |
| v0.52.0 | `hostprobe-report.v1` | `findings.rows.name` | added | The row `mount(tmpfs,/tmp) in unshare(NEWUSER+maps,NEWNS)` (T-670). | cdd37ab17bb035047f806acc54582e11fd1740a117e69d4a5202ba59e339e50a |
| v0.59.0 | `hostprobe-report.v1` | `findings.rows.name` | added | The row `chroot(/tmp) in unshare(NEWUSER+maps)` (T-744). | ad72e1bf4abadc5ecc8525ebf4d7a1d2cbb4b102c5a4bb6a0927060797f512cf |
| v0.60.0 | `hostprobe-report.v1` | `findings.rows.name` | added | 20 rows of the host classes of podssh and podnet (T-714, T-715, T-745). | b69b45f344a9e62af1721eeb231e3b7d6084be1583046fc25cd79f1944bf4ccf |
| v0.61.0 | `hostprobe-report.v1` | `findings.rows.name` | added | 9 rows that send a packet out (T-751). | ec59f6207da7a3017f489f7b48ae391e13e17b40d66b76354acb7ff1d33c90d9 |
| v0.70.0 | `hostprobe-report.v1` | `findings.rows.name` | added | The rows of a clone with new user and network namespaces, and `process_vm_writev(own pid)` (T-866). | 681b17f1f4ee445a9e60e5bad23fd994dfb40ae8efe14028a9ddec4d4e9939f4 |
| v0.71.0 | `job-offer.v1` | `cache` | added | `key` and `mode` (`rw`, `ro`, `none`) (T-923). | 83faf2bcc5d71eece4950a63e5f5257398751ef13a9c602aa8c08899790575d5 |
| v0.71.0 | `job-offer.v1` | `sandbox` | added | `image` by digest, `command`, `idle_s`, `max_s` (T-923, call C783). | 83faf2bcc5d71eece4950a63e5f5257398751ef13a9c602aa8c08899790575d5 |
| v0.71.0 | `job-offer.v1` | `trust_inputs.forge` | added | The host name of the forge, in lower case (T-923). | 83faf2bcc5d71eece4950a63e5f5257398751ef13a9c602aa8c08899790575d5 |
| v0.71.0 | `run-report.v1` | `arch` | added | `x86_64` or `aarch64` (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `assigned` | added | The real job that the runner got, and the verdict `keep` or `end` (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `cache_read_bytes` | added | A count or `unknown` (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `cache_written_bytes` | added | A count or `unknown` (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `destroy_s` | added | Seconds, rounded up (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `disk_peak_bytes` | added | A count or `unknown` (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `image_digest` | added | `sha256:HEX` (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `log_tail` | added | UTF-8, at most 65536 bytes, scrubbed by the writer (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `net_rx_bytes` | added | A count or `unknown` (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `net_tx_bytes` | added | A count or `unknown` (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `prepare_s` | added | Seconds, rounded up (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `run_s` | added | Seconds, rounded up (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `runner_version` | added | The version of the runner (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `start_s` | added | Seconds, rounded up (T-923). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.71.0 | `run-report.v1` | `unknown_reasons` | added | Why each measured field is `unknown` (T-923, call C783). | 325ec2a9929af72b0e761beb97af07a69dd4ab43abdf190588077d072608bb8d |
| v0.72.0 | `broker-policy.v1` | `*` | text | The file comes from the type `Policy` of pod-broker; the words come from its doc comments (T-922). | fe30116083fa2b22f4fd1b228064ebbed23242ea482ef5c9ac7d3c5b2dc6c31c |
| v0.72.0 | `log.v1` | `*` | text | The file comes from the audit `Line` of pod-broker; the words come from its doc comments (T-922). | 4c4ac30ca0f843883d76f1af409793318a971010f9e3cccf4f9d128bd7c650ef |
| v0.72.0 | `source-reply.v1` | `*` | new | The reply of a source of jobs to podrunner: `hello`, `events`, `credential`, `keep`, `end`, `done`, `error`; from podrunner's source wire, version 1, at `ca8c308` (T-922). `done` refuses an unknown field. | d4e434e6f3cd8cd2ac966abf2eb153ee6483e3877f64da3bd3daeaf0b611ddae |
| v0.72.0 | `source-request.v1` | `*` | new | A request of podrunner to a source of jobs: `hello` (with `host`), `next`, `ack`, `claim`, `mint`, `report`, `audit`, `withdraw`, `release`, `assigned`; from podrunner's source wire, version 1, at `ca8c308` (T-922). | a446eef6c18081f46fb3fd3f6a4b81f4411df74853ca69b7aa70000a5adad35b |
| v0.72.0 | `status.v1` | `*` | new | The status of a host of podrunner, from its `status.v1` at `ca8c308` (T-922); `schema` is the constant 1, and an unknown field is refused. | 0d2eb66aead37ab03ad70f1a81367371ec161a949a480d97d0ac23eee4fcc3c9 |
| v0.73.0 | `status.v1` | `sources.draining` | added | An operator drained the source: it takes no new offer; `false` when it is missing (T-947, PodUtils/podrunner#305). | 91bcc68be2584495a4928e1a4a0a9d390cc6d5967130c2ae31ee608419694fcc |
| v0.73.0 | `status.v1` | `max_units` | added | The most units of the host across its kinds; `null` or missing is no cap (T-947). | 91bcc68be2584495a4928e1a4a0a9d390cc6d5967130c2ae31ee608419694fcc |
| v0.73.0 | `status.v1` | `units` | added | The units that run on the host now; `0` when it is missing (T-947). | 91bcc68be2584495a4928e1a4a0a9d390cc6d5967130c2ae31ee608419694fcc |
| v0.77.0 | `release-index.v1` | `*` | new | The release index of a product: the tag, the date, the commit, the signature of `SHA256SUMS` with its identity and issuer, each file with its SHA-256, size and target, the SBOM and the acceptance (T-104). | 0d9a1e8fc12ce201318b203ce4b3c2fa6481e77072232ef23ecad19d99be66ef |
| v0.78.0 | `broker-policy.v1` | `credentials` | added | The placeholder credentials of a job: each with `placeholder`, `secret` (the name of a secret whose value the host gives at the load), `hosts` and `in` (`header`, `basic`, `query`, `body`); the TLS end of the broker swaps a placeholder for its value and scrubs each answer (T-100; githome G-35 on GitHub #223). | 53d928b07154054009aee5cfba192a69823f65d6cac3fd00fce05f721256c733 |
| v0.79.0 | `acceptance.v1` | `*` | new | The acceptance of a release: each ask id of a tracker that the release passes, with its tests, from `TODO/ACCEPTANCE.md` by `cargo todo acceptance --json` (T-105). | 58b2aea300c4fd51d66d42e27e9902bddb74e31ec6ec8da36a82f6bb6d96ab8e |
| v0.80.0 | `control.v1` | `*` | new | One line of the control API of a program (`pod-control`): a request (`schema`, `id`, `method`, `params`, `for`) or an answer (`schema`, `id`, `ok`, `result` or `error` with `code` and `detail`); the params and the results of each method of the catalogue under `$defs`, and the catalogue itself (T-103). | b61630ac42ce65ff545a42fb7e2e805e68dd0cb6756a8697b27163142497b0e2 |
| v0.82.0 | `log.v1` | `class` | added | The class values `permission` (71) and `suite` (78) of the harness. | b8b586da44389c641916d37446447db081c4806cc53b6c2618296ea52d01da59 |
| v0.82.1 | `run-report.v1` | `unknown_reasons` | added | The keys `claim_to_first_step_s`, `prepare_s`, `start_s`, `run_s`, `destroy_s`: why a time is absent; a reason of a present time is refused (T-1098, PodUtils/podrunner#342, call C903). | d88b0b9fa1e797c61e819568967221b92657f58818c67cd1b64b33b4b4d24d76 |
| v0.83.0 | `job-offer.v1` | `trust_inputs.head_is_fork` | text | `yes` when the repository of the head is another repository than the repository of the job, `no` for an event that is not a pull request; not the `fork` flag of the head (T-1160, podrunner `e629fa8`). | b8e982f3b06271422a642640650834c2dc24f569221ff0c460e6779bddeb37b3 |
| v0.83.0 | `log.v1` | `class` | added | The class values `cantcreate` (73) and `internal` (70) of PodUtils/podssh#352 (T-1235). | 1c210602aa854ae774a262e1ad9dee1f49eaaa1440ab331cc1a28c5f9c210ca6 |
| v0.83.0 | `source-reply.v1` | `keep.trust_inputs.head_is_fork` | text | The text of `trust_inputs.head_is_fork` of `job-offer.v1` (T-1160). | 617d8c322012fe8a9151cb311ed844eb52a6c89e8f16bf97c0c2309ada3aa65b |
| v0.83.0 | `source-request.v1` | `assigned.real.head_is_fork` | text | A description: true when the head is another repository than `repository` (T-1160). | 3a360c9ae3b6c3ed76aa611d68c72b3a28ff31b48ffa9566b62e15c3734e1c78 |
| v0.84.0 | `source-request.v1` | `assigned.real.ref` | added | The full ref of the job (`GITHUB_REF`): at most 256 bytes, no control character; absent when the hook does not know it (T-1362, PodUtils/podrunner#352). | 6ec3a7a2661fcbb7ed833901dd226125575f77e0c8f45ce18d0b3f70f2927bca |
| v0.84.0 | `source-request.v1` | `assigned.real.repo_id` | added | The numeric id of the repository (`GITHUB_REPOSITORY_ID`); absent when the hook does not know it (T-1362, PodUtils/podrunner#352). | 6ec3a7a2661fcbb7ed833901dd226125575f77e0c8f45ce18d0b3f70f2927bca |
| v0.84.0 | `log.v1` | `class` | added | The class value `data` (65, `EX_DATAERR`) of PodUtils/podssh#352 (T-1238). | 58fe3bcb786c9fc6d81fdd5154f62b9f68d1f494333041844ab42e0d3f460913 |
| v0.84.0 | `run-report.v1` | `unit.start` | added | How the unit started: `cold` or `warm`; absent when the runner does not say (T-1370, PodUtils/podrunner#353). | c7f69dd7d13ff635e5042078176f2824c720a4af591738744151c8e83df51d4e |
| v0.84.0 | `run-report.v1` | `unit.warm_s` | added | The seconds, rounded up, that the unit waited warm before its claim (T-1370, PodUtils/podrunner#353). | c7f69dd7d13ff635e5042078176f2824c720a4af591738744151c8e83df51d4e |
| v0.84.0 | `run-report.v1` | `unit.boot_s` | added | The seconds from the start of the unit to the ready mark of its script (T-1370, PodUtils/podrunner#353). | c7f69dd7d13ff635e5042078176f2824c720a4af591738744151c8e83df51d4e |
| v0.84.0 | `run-report.v1` | `unknown_reasons` | added | The keys `boot_s` and `warm_s`: a reason of an absent time of the unit (T-1370, PodUtils/podrunner#353). | c7f69dd7d13ff635e5042078176f2824c720a4af591738744151c8e83df51d4e |
| v0.84.0 | `status.v1` | `kinds.warm` | added | The warm units of a kind: `target`, `booting`, `ready` and `paused_reason`; absent when the kind keeps none (T-1370, PodUtils/podrunner#353). | 78428c0c35069f286bf8aba916dab1fbedb9e3da16681f2fd5cb530eedc9fbbb |
| v0.84.0 | `status.v1` | `warm_units` | added | The warm units of the host now; default 0 (T-1370, PodUtils/podrunner#353). | 78428c0c35069f286bf8aba916dab1fbedb9e3da16681f2fd5cb530eedc9fbbb |
| v0.87.0 | `run-report.v1` | `unit.limits` | added | The limits that the driver applied to the unit: `memory_bytes`, `cpus`, `pids` and `disk_bytes`, each absent when the unit had no such limit (T-1529, PodUtils/podrunner#367). | 65e6d4d98b7893105652688fff014deaa8ad37dd3689217077e6d393ef3a6e0e |
| v0.87.0 | `status.v1` | `no_tier_served_causes` | added | The causes of `no_tier_served`: a list of `source`, `kind`, `cause` and `fix`; absent when empty (T-1550, PodUtils/podrunner#375). | ed5a93b6f751b69b7cdfa3136d7f42e05dfb322c4f8d92a2ab78cba2b63f60f4 |
| v0.88.0 | `log.v1` | `class` | added | The class value `ioerr` (74, `EX_IOERR`) of PodUtils/podssh#363 ask 3 (T-1413). | 46641e137a09d012741b3acb4eeb08c5c841a6e8185b2810308348a81a1e3a0f |
| v0.88.0 | `release-index.v1` | `version` | added | The tag `NAME-VERSION` of static-pkgs (`qemu-11.1.3.1`): a second form of the `pattern`, and `maxLength` 64 (T-1861). | 2f9fbd51020f2ff242ed594955bd2cf50c99bd9688c65837009e5f281bd75ac2 |
| v0.90.0 | `hostprobe-report.v1` | `findings.rows.name` | added | The row `prctl(PR_SET_SYSCALL_USER_DISPATCH)` of `probes::DISPATCH` (T-2065, PodUtils/podvm#751). | de701a2e60fc360b5dc70db1f650834c7906f414d28673c78ad66a3eb70b9d9d |
| v0.90.0 | `services-set.v1` | `*` | new | The effective set of services of `pod-services` as JSON, each service with its side (`own` or `third`) and the URL of each endpoint (T-112, GitHub #35, A-S-04). | 14e79161bfccc2a713ee549dff98cba0d004018efee688aff12d73f4e3779b11 |
| v0.90.0 | `broker-policy.v1` | `credentials.ports` | added | The ports of the hosts of a credential that get the value; none: each port (T-1664, GitHub #276, C1641). | 5578ba4c448af6f3a22dbffb7921b86b3a88d49d278b1887217243a5cf628c28 |
| v0.90.0 | `broker-policy.v1` | `credentials.paths` | added | The path prefixes of a credential that get the value, on whole segments; none: each path (T-1664, GitHub #276, C1641). | 5578ba4c448af6f3a22dbffb7921b86b3a88d49d278b1887217243a5cf628c28 |
| v0.90.0 | `broker-policy.v1` | `credentials.headers` | added | The exact names of the headers of the place `header`; none: each header but the ones that the broker checks or writes (T-1664, GitHub #276, C1641). | 5578ba4c448af6f3a22dbffb7921b86b3a88d49d278b1887217243a5cf628c28 |
| v0.91.0 | `hostprobe-ladder.v1` | `*` | new | The rungs of a box of pod-hostprobe: each rung with `available`, `isolation_grade`, `reason` and `fix`, the `minimum` and the `selected` rung (T-3008, GitHub #309). | 22fc91b16e1b7e96e6c723921cd51afca508f02f99a9e4a729516dee7767056b |
| v0.91.0 | `hostprobe-report.v1` | `findings.rows.name` | added | The row `mknod(chr 4:1 /tmp/ttyprobe)`: a device that Incus and LXD do not make for a process with no `CAP_MKNOD` (T-2998, GitHub #316). | 26ff05f32f30f716ae162bec3c49228b1aca3af2d6c5e3736ee83630f03cb5bf |
| next | `podos-artifact.v1` | `*` | new | The manifest `podos-artifact-1` of a target of podos: a kernel, a build, an image (`kind` `image`: `trust`, `oci`, `erofs_algorithms`, `rungs`) and a set of one architecture (`kind` `set`: `kernels`, `set_digest`, `tuples`) (T-3001, GitHub #308, PodUtils/podos#26 ask 3). | 1c65582de335648163d885b5695864c9ee70c72df88d85c1fa5a7e71f438c038 |
| next | `podos-artifact.v1` | `host_notes` | added | The constraints of a kernel that runs on a host (`pvm-host`): `about`, `cmdline`, `cmdline_not_needed`, `cpu_features`, `grade`, `kvm_sub_modules`, `module`, `module_conflicts` and `security`; only a kernel has it (T-3526). | 1c65582de335648163d885b5695864c9ee70c72df88d85c1fa5a7e71f438c038 |
| next | `podos-artifact.v1` | `*` | new | The manifest `podos-artifact-1` of a target of podos: a kernel, a build, an image (`kind` `image`: `trust`, `oci`, `erofs_algorithms`, `rungs`) and a set of one architecture (`kind` `set`: `kernels`, `set_digest`, `tuples`) (T-3001, GitHub #308, PodUtils/podos#26 ask 3). | 72254162304b04ee04c063ff49da19dc4b5bf9a5c6b4a624efaf600a04ffbce2 |
| next | `podos-artifact.v1` | `host_notes` | added | The constraints of a kernel that runs on a host (`pvm-host`): `about`, `cmdline`, `cmdline_not_needed`, `cpu_features`, `grade`, `kvm_sub_modules`, `module`, `module_conflicts` and `security`; only a kernel has it (T-3526). | 72254162304b04ee04c063ff49da19dc4b5bf9a5c6b4a624efaf600a04ffbce2 |
| next | `hostprobe-report.v1` | `findings.rows.name` | added | The rows `subid(caller)`, `subid(root)`, `newuidmap` and `newgidmap` (T-3457, GitHub #318, #320). | fa0be72004a934a8782950f53f8af1fc47aa3abe324170fb93f79df76d7129dc |
| next | `hostprobe-report.v1` | `findings.rows.name` | added | The rows `mount(proc) in NEWUSER+NEWPID`, `mount(proc) in NEWUSER+NEWNS` and `bind(/proc) in NEWUSER+NEWNS` (T-3461, GitHub #320, PodUtils/podvm#806). | fa0be72004a934a8782950f53f8af1fc47aa3abe324170fb93f79df76d7129dc |
| next | `hostprobe-report.v1` | `selection.isolation` | added | What the host can open at the selected rung: `user`, `pid`, `proc`, `net` (T-3462, GitHub #320). | fa0be72004a934a8782950f53f8af1fc47aa3abe324170fb93f79df76d7129dc |
| next | `hostprobe-report.v1` | `findings.rows.name` | added | The row `netns wire` (T-3460, GitHub #319, #320). | fa0be72004a934a8782950f53f8af1fc47aa3abe324170fb93f79df76d7129dc |
| next | `hostprobe-ladder.v1` | `rungs.isolation` | added | What an available rung isolates on this host: `user`, `pid`, `proc`, `net` (T-3462, GitHub #320). | 03393793075ae96ec184f45285d8a0a2dcc97d32fcd7dadbb4792f8a1123ba75 |
| next | `hostprobe-ladder.v1` | `rungs.isolation.net` | text | The description of `net` says `tun` or `veth` (T-3460). | 03393793075ae96ec184f45285d8a0a2dcc97d32fcd7dadbb4792f8a1123ba75 |
