# Prebuilt development workflow

GitHub Actions runs the existing release build and validation suite once per
push. A successful push publishes an artifact named
`pop-linux-x86_64-<full commit SHA>` for 30 days. Artifacts are not committed to Git. The stable release also provides the verified binary archive; see [release installation](RELEASE.md). No changes to runtime compilation flags.

## Owner: install/update without Cargo

In a clean checkout of the intended development revision, run:

    bash build.sh --ci

Requires GitHub CLI authenticated with access to YASHAS-MN/POP; install
`gh` and run `gh auth login` once if needed. GitHub CLI finds a successful
push run for exactly HEAD, then downloads only its named artifact. If CI is
pending, absent, failed or artifact expired, the command fails (no hidden local
compile). If using the browser instead, download the matching artifact from
the successful Actions run, extract it, and run from the checkout:

    bash build.sh --ci --from-dir /absolute/path/to/extracted/artifact

The manual path checks commit and checksum but cannot authenticate the
artifact's origin. Only download from the trusted repository's successful
workflow; never use a random attachment as executable code. SHA-256 detects
corruption and mismatch, not a malicious publisher. The script also checks
Linux x86_64 and glibc version (conservative build-system floor). It replaces
the checkout binary atomically after verification, never changes installed
service or state. Existing service remains live until the owner elects to
upgrade.

To deploy a new revision: follow DESKTOP.md to uninstall just the old service
and reinstall from the new worktree; this keeps the CA and paired session.
Re-enable desktop controls after reinstall, power only by explicit opt-in.
Keep the old checkout/binary as rollback. No root privileges needed for POP.

To run a controlled fixture without compiling:

    python3 tests/v03.py
    python3 tests/benchmark_desktop.py --seconds 30

Cargo unit tests run in CI; don't run them on the laptop unless needed for
development. Local fallback when offline:

    CARGO_BUILD_JOBS=2 nice -n 10 bash build.sh

The job cap and lower priority limit concurrent compiler activity but do not
guarantee a particular CPU percentage. Avoid changing release flags just to
make tests compile faster.

## Validation

The fixture test exercises acceptance of a valid artifact and rejection of
wrong commit, altered bytes, incompatible glibc and dirty checkout. CI also
packages and reimports its actual tested release binary. Neither this test nor
CI demonstrates laptop glibc/runtime compatibility; run the fixture above on
the owner system. Existing v0.3 owner benchmark: idle PSS 2.694 MiB, 0% observed
CPU, active PSS 2.694 MiB, 0.0333% one-core CPU, one thread. This workflow
does not alter the backend or those runtime settings.

